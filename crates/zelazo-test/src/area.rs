//! Text areas: the caret moves by the lines the text is wrapped into, as the area paints them.
use zelazo_app::{AnyMsg, Modifiers};
use zelazo_behavior::{byte_to_char, char_to_byte};
use zelazo_ir::{Node, NodeKey, Role, Value, WritingDirection};
use zelazo_layout::Point;

use crate::{HarnessError, cause::Reason, harness::HarnessCore, input::KeyOutcome, pointer};

/// The value of a text area and where each caret place stands in the window.
pub(crate) struct Wrapped {
    value: String,
    places: Vec<(f32, u32)>,
    line_height: f32,
    left: f32,
    top: f32,
    direction: WritingDirection,
}

impl Wrapped {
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
        let line = ((point.y - self.top) / self.line_height).floor().max(0.0) as u32;
        line.min(self.last_line())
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
    /// The wrapped lines of the text area `key`; `None` for any other node.
    pub(crate) fn wrapped(&mut self, key: &NodeKey) -> Result<Option<Wrapped>, HarnessError> {
        let Some(field) = self.runtime.node().find(key) else {
            return Ok(None);
        };
        let (Role::TextArea, Some(Value::Text(value))) = (field.role, field.state.value.clone()) else {
            return Ok(None);
        };
        let Some((text_key, token, _)) = pointer::first_text(field) else {
            return Ok(None);
        };
        let placement = field.find(&text_key).and_then(|text| text.style.effects.text);
        let align = placement.unwrap_or_default().align;
        let direction = direction_of(self.runtime.node(), &text_key);
        let Ok(typography) = self.runtime.theme().typography(&token) else {
            return Ok(None);
        };
        let Some(rect) = self.layout()?.get(&text_key).map(|placed| placed.rect) else {
            return Ok(None);
        };
        let places = self
            .text
            .with(|engine| engine.wrapped_carets(&value, &typography, rect.width, align, direction))
            .into_iter()
            .map(|place| (place.x, place.line))
            .collect();
        Ok(Some(Wrapped {
            value,
            places,
            line_height: typography.line_height,
            left: rect.x,
            top: rect.y,
            direction,
        }))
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

    /// Up or Down in a focused text area: the caret goes to the nearest place of the line above or below, to the
    /// start or the end from the first or the last line; Shift selects.
    pub(crate) fn move_line(&mut self, down: bool, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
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
        let (x, line) = wrapped
            .places
            .get(byte_to_char(&wrapped.value, caret))
            .copied()
            .unwrap_or((0.0, 0));
        let target = match (down, line.checked_sub(1)) {
            (true, _) if line < wrapped.last_line() => wrapped
                .nearest_on(line + 1, x)
                .map(|index| char_to_byte(&wrapped.value, index)),
            (true, _) => Some(end),
            (false, Some(above)) => wrapped
                .nearest_on(above, x)
                .map(|index| char_to_byte(&wrapped.value, index)),
            (false, None) => Some(0),
        };
        let caret = target.unwrap_or(caret);
        let anchor = if modifiers.shift { anchor } else { caret };
        self.runtime.ui_mut().set_caret(&focus, caret, anchor);
        self.dirty.add(Reason::Keyboard);
        Ok(KeyOutcome::CaretMoved)
    }
}
