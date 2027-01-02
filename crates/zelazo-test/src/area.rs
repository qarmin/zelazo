//! Text areas: the caret moves by the lines the text is wrapped into, as the area paints them.
use std::ops::Range;

use zelazo_app::{AnyMsg, Key, Modifiers};
use zelazo_behavior::{TextField, TurningText, byte_to_char, char_to_byte};
use zelazo_ir::{Node, NodeKey, Role, TextAlign, Value, WritingDirection};
use zelazo_layout::{Layout, Point, Rect};
use zelazo_text::{TextEngine, base_direction};
use zelazo_theme::Typography;

use crate::{HarnessError, cause::Reason, harness::HarnessCore, input::KeyOutcome, pointer, undo::EditKind};

/// Where a key takes the caret of a text area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AreaStep {
    Line { down: bool },
    Page { down: bool },
    LineStart,
    LineEnd,
}

/// Where the caret that went up or down wants to be on every line, as long as nothing else moved it.
#[derive(Debug)]
pub(crate) struct Column {
    key: NodeKey,
    caret: usize,
    x: f32,
}

impl Column {
    fn is_at(&self, key: &NodeKey, caret: usize) -> bool {
        self.key == *key && self.caret == caret
    }
}

/// The value of a text area and where each caret place stands in the window.
pub(crate) struct Wrapped {
    value: String,
    places: Vec<(f32, u32)>,
    /// Of every line, from the top of the text.
    tops: Vec<f32>,
    line_height: f32,
    typography: Typography,
    wrap: (f32, TextAlign),
    left: f32,
    top: f32,
    direction: WritingDirection,
}

impl Wrapped {
    /// `None` for a text without right-to-left letters.
    pub(crate) fn turning(&self) -> Option<TurningText> {
        let base = base_direction(&self.value, self.direction);
        TurningText::new(&self.value, self.places.iter().copied(), base)
    }

    /// The place on `line` nearest to `x`, as a char index.
    fn nearest_on(&self, line: u32, x: f32) -> Option<usize> {
        self.places
            .iter()
            .enumerate()
            .filter(|(_, place)| place.1 == line)
            .min_by(|a, b| (a.1.0 - x).abs().total_cmp(&(b.1.0 - x).abs()))
            .map(|(index, _)| index)
    }

    fn last_line(&self) -> u32 {
        self.places.iter().map(|place| place.1).max().unwrap_or(0)
    }

    fn line_at(&self, point: Point) -> u32 {
        let above = self.tops.partition_point(|top| *top <= point.y - self.top);
        u32::try_from(above.saturating_sub(1)).map_or(0, |line| line.min(self.last_line()))
    }

    pub(crate) fn caret_rect(&self, caret: usize) -> Rect {
        let place = self.places.get(byte_to_char(&self.value, caret)).or(self.places.last());
        let (x, line) = place.copied().unwrap_or((0.0, 0));
        let top = self.tops.get(line as usize).copied().unwrap_or(0.0);
        Rect::new(self.left + x, self.top + top, 0.0, self.line_height)
    }

    /// Whether a window point lies past the end of the text of its line.
    pub(crate) fn is_beyond(&self, point: Point) -> bool {
        let line = self.line_at(point);
        let on_line = self.places.iter().filter(|place| place.1 == line).map(|place| place.0);
        let x = point.x - self.left;
        match self.direction {
            WritingDirection::Ltr => x > on_line.fold(f32::NEG_INFINITY, f32::max),
            WritingDirection::Rtl => x < on_line.fold(f32::INFINITY, f32::min),
        }
    }

    /// Whether one of these `chars` is under a window point.
    pub(crate) fn covers(&self, engine: &mut TextEngine, chars: &Range<usize>, point: Point) -> bool {
        let line = self.line_at(point);
        let (x, y) = (point.x - self.left, point.y - self.top);
        let line_top = self.tops.get(line as usize).copied().unwrap_or(0.0);
        if !(line_top..line_top + self.line_height).contains(&y) {
            return false;
        }
        engine
            .selected_spans(&self.value, &self.typography, chars, Some(self.wrap), self.direction)
            .iter()
            .any(|span| span.line == line && (span.left..span.right).contains(&x))
    }

    /// The byte of the value nearest to a window point.
    pub(crate) fn caret_at(&self, point: Point) -> usize {
        let index = self.nearest_on(self.line_at(point), point.x - self.left).unwrap_or(0);
        char_to_byte(&self.value, index)
    }
}

/// The direction the text of `key` runs in: what the nearest node names, itself or above it (`Style::direction`).
pub(crate) fn direction_of(root: &Node, key: &NodeKey) -> WritingDirection {
    let mut stack = vec![(root, WritingDirection::default())];
    while let Some((node, above)) = stack.pop() {
        let direction = node.style.effects.direction.unwrap_or(above);
        if node.key == *key {
            return direction;
        }
        stack.extend(node.children.iter().map(|child| (child, direction)));
    }
    WritingDirection::default()
}

impl HarnessCore {
    /// How the text node `key` is set, the parts of its text with faces of their own included.
    pub(crate) fn typography_of_text(&self, key: &NodeKey) -> Option<Typography> {
        let style = &self.runtime.node().find(key)?.style;
        let theme = self.runtime.theme();
        let mut typography = theme.typography_of(style.typography.as_ref()).ok()?;
        theme.set_parts(&mut typography, &style.effects.text_spans, drop);
        Some(typography)
    }

    /// The wrapped lines of the text area `key`; `None` for any other node.
    pub(crate) fn wrapped(&mut self, key: &NodeKey) -> Result<Option<Wrapped>, HarnessError> {
        let wraps = |node: &Node| matches!(node.role, Role::TextArea | Role::SelectableText);
        if !self.runtime.node().find(key).is_some_and(wraps) {
            return Ok(None);
        }
        self.ensure_frame()?;
        Ok(self.hit_layout().and_then(|layout| self.wrapped_in(layout, key)))
    }

    /// [`Self::wrapped`] as `layout` has it.
    pub(crate) fn wrapped_in(&self, layout: &Layout, key: &NodeKey) -> Option<Wrapped> {
        let field = self.runtime.node().find(key)?;
        let (Role::TextArea | Role::SelectableText, Some(Value::Text(value))) = (field.role, field.state.value.clone())
        else {
            return None;
        };
        let (text_key, ..) = pointer::first_text(field)?;
        let placement = field.find(&text_key).and_then(|text| text.style.effects.text);
        let align = placement.unwrap_or_default().align;
        let direction = direction_of(self.runtime.node(), &text_key);
        let typography = self.typography_of_text(&text_key)?;
        let placed = layout.get(&text_key)?;
        let (rect, width) = (placed.rect, placed.exact_width);
        let (places, tops) = self.text.with(|engine| {
            let places = engine.wrapped_carets(&value, &typography, width, align, direction);
            let tops = engine.line_tops(&value, &typography, (width, align, direction));
            (places, tops)
        });
        let places = places.iter().map(|place| (place.x, place.line)).collect();
        Some(Wrapped {
            value,
            places,
            tops,
            line_height: typography.line_height,
            typography,
            wrap: (width, align),
            left: rect.x,
            top: rect.y,
            direction,
        })
    }

    /// `point` moved onto a line of a scrolled text area that is in view whole: the caret a drag leads there never makes
    /// the area scroll by itself, which the drag at the edge does at its own speed.
    pub(crate) fn on_shown_line(&mut self, key: &NodeKey, point: Point) -> Result<Point, HarnessError> {
        let area = self
            .runtime
            .node()
            .find(key)
            .filter(|field| field.role == Role::TextArea);
        let padding = area.map_or_default(|area| area.layout.padding);
        let line = area
            .and_then(pointer::first_text)
            .and_then(|(_, token, _)| self.runtime.theme().typography(&token).ok())
            .map(|typography| typography.line_height);
        let layout = self.layout()?;
        let (Some(line), Some(placed)) = (line, layout.get(key)) else {
            return Ok(point);
        };
        let (first, last) = (
            placed.rect.y + padding.top + line,
            placed.rect.bottom() - padding.bottom - line,
        );
        if placed.scroll_range().height <= 0.0 || first >= last {
            return Ok(point);
        }
        Ok(Point {
            y: point.y.clamp(first, last),
            ..point
        })
    }

    /// What `key` means in the focused text area; `None` for any other node and key.
    pub(crate) fn area_step(&self, key: Key, modifiers: Modifiers) -> Option<AreaStep> {
        match self.focused_role() {
            Some(Role::TextArea) => {}
            // Nobody sees its caret move, so it only takes the end of a selection along.
            Some(Role::SelectableText) if modifiers.shift => {}
            _ => return None,
        }
        match key {
            Key::Up => Some(AreaStep::Line { down: false }),
            Key::Down => Some(AreaStep::Line { down: true }),
            Key::PageUp => Some(AreaStep::Page { down: false }),
            Key::PageDown => Some(AreaStep::Page { down: true }),
            Key::Home if !modifiers.ctrl => Some(AreaStep::LineStart),
            Key::End if !modifiers.ctrl => Some(AreaStep::LineEnd),
            _ => None,
        }
    }

    /// Moves the caret of the focused text area by the lines it shows. Going up or down it keeps its column across
    /// shorter lines; from the first line up it goes to the start, from the last one down to the end.
    pub(crate) fn move_in_area(&mut self, step: AreaStep, extend: bool) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, true)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        let Some(wrapped) = self.wrapped(&focus)? else {
            return Ok(KeyOutcome::Ignored);
        };
        let end = wrapped.value.len();
        let (caret, anchor) = self
            .runtime
            .ui()
            .text
            .get(&focus)
            .map_or((end, end), |cursor| (cursor.caret, cursor.anchor));
        let place = wrapped.places.get(byte_to_char(&wrapped.value, caret)).copied();
        let (x, line) = place.unwrap_or((0.0, 0));
        let column = self.column.take();
        let x = column.map_or(x, |column| if column.is_at(&focus, caret) { column.x } else { x });
        let last = wrapped.last_line();
        let on_line = |line: u32| wrapped.nearest_on(line, x).map(|at| char_to_byte(&wrapped.value, at));
        let vertical = |down: bool, lines: u32| match down {
            true if line == last => Some(end),
            true => on_line(line.saturating_add(lines).min(last)),
            false if line == 0 => Some(0),
            false => on_line(line.saturating_sub(lines)),
        };
        let edge = |at: Option<usize>| at.map(|at| char_to_byte(&wrapped.value, at));
        let column_ends = match step {
            AreaStep::Line { down } | AreaStep::Page { down } => line == if down { last } else { 0 },
            AreaStep::LineStart | AreaStep::LineEnd => true,
        };
        let target = match step {
            AreaStep::Line { down } => vertical(down, 1),
            AreaStep::Page { down } => vertical(down, self.lines_of_a_page(&focus, wrapped.line_height)?),
            AreaStep::LineStart => edge(wrapped.places.iter().position(|place| place.1 == line)),
            AreaStep::LineEnd => edge(wrapped.places.iter().rposition(|place| place.1 == line)),
        };
        let caret = target.unwrap_or(caret);
        if !column_ends {
            self.column = Some(Column {
                key: focus.clone(),
                caret,
                x,
            });
        }
        let anchor = if extend { anchor } else { caret };
        self.runtime.ui_mut().set_caret(&focus, caret, anchor);
        self.show_caret(&focus);
        self.dirty.add(Reason::Keyboard);
        Ok(KeyOutcome::CaretMoved)
    }

    /// Deletes the selection of the focused text field, or from the caret to the start or the `end` of its line: the
    /// one a text area shows, all of a field of one line.
    pub(crate) fn delete_to_edge(&mut self, end: bool) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, true)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        let editable = self
            .runtime
            .node()
            .find(&focus)
            .is_some_and(|node| node.role != Role::SelectableText && !node.state.read_only);
        if !editable {
            return Ok(KeyOutcome::Ignored);
        }
        let cursor = self.runtime.ui().text.get(&focus).copied();
        if cursor.is_none_or(|cursor| cursor.caret == cursor.anchor) {
            let step = if end { AreaStep::LineEnd } else { AreaStep::LineStart };
            if self.focused_role() == Some(Role::TextArea) {
                self.move_in_area(step, true)?;
            } else {
                self.edit_text(&focus, EditKind::Other, |field| {
                    if end {
                        field.move_end(true);
                    } else {
                        field.move_home(true);
                    }
                    false
                })?;
            }
        }
        let changed = self.edit_text(&focus, EditKind::Other, |field| {
            field.has_selection() && TextField::delete(field)
        })?;
        Ok(if changed {
            KeyOutcome::Edited
        } else {
            KeyOutcome::CaretMoved
        })
    }

    /// The whole lines the box of a text area has room for, less one that stays in sight.
    fn lines_of_a_page(&mut self, key: &NodeKey, line_height: f32) -> Result<u32, HarnessError> {
        let padding = self.runtime.node().find(key).map_or_default(|area| area.layout.padding);
        let height = self.layout()?.get(key).map_or(0.0, |placed| placed.rect.height);
        let lines = ((height - padding.top - padding.bottom) / line_height).floor();
        Ok((lines as u32).saturating_sub(1).max(1))
    }
}
