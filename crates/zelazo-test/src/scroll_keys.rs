//! The arrows, Page Up, Page Down, Home and End scroll what the focus is in when nothing else takes them, so that a page of text with no
//! control in it can be read without a pointer.

use zelazo_app::{AnyMsg, Key, Modifiers};
use zelazo_ir::{Layer, NodeKey, Pan, Role};
use zelazo_layout::{Layout, NodeLayout};

use crate::{HarnessError, KeyOutcome, Side, cause::Reason, harness::HarnessCore, list_keys::list_role};

/// What an arrow scrolls by, as in browsers.
const LINE: f32 = 40.0;
/// What a page key leaves of the page before in sight, so that the eye finds where it was.
const KEPT_OF_PAGE: f32 = 40.0;

#[derive(Clone, Copy)]
enum Reach {
    Line,
    Page,
    End,
}

#[derive(Clone, Copy)]
struct Turn {
    across: bool,
    onward: bool,
    reach: Reach,
}

impl Turn {
    fn of(key: Key) -> Option<Self> {
        let (across, onward, reach) = match key {
            Key::Left => (true, false, Reach::Line),
            Key::Right => (true, true, Reach::Line),
            Key::Up => (false, false, Reach::Line),
            Key::Down => (false, true, Reach::Line),
            Key::PageUp => (false, false, Reach::Page),
            Key::PageDown => (false, true, Reach::Page),
            Key::Home => (false, false, Reach::End),
            Key::End => (false, true, Reach::End),
            _ => return None,
        };
        Some(Self { across, onward, reach })
    }

    fn page(side: Side) -> Self {
        Self {
            across: matches!(side, Side::Left | Side::Right),
            onward: matches!(side, Side::Right | Side::Bottom),
            reach: Reach::Page,
        }
    }

    fn range(self, placed: &NodeLayout) -> f64 {
        let range = placed.scroll_range();
        if self.across { range.width } else { range.height }
    }

    /// By how much it moves `placed`; a box of pages (`Element::drag_pages`) turns whole ones.
    fn by(self, placed: &NodeLayout, page: Option<f32>) -> (f32, f32) {
        let length = if self.across {
            placed.rect.width
        } else {
            placed.rect.height
        };
        let far = match (self.reach, page) {
            // Not less than the range where an `f32` only comes near it; the box stops at its end.
            (Reach::End, _) => (self.range(placed) as f32).next_up(),
            (_, Some(page)) => page,
            (Reach::Line, None) => LINE,
            (Reach::Page, None) => (length - KEPT_OF_PAGE).max(length / 2.0),
        };
        let by = if self.onward { far } else { -far };
        if self.across { (by, 0.0) } else { (0.0, by) }
    }
}

impl HarnessCore {
    /// Scrolls by a key nothing wanted: what scrolls in the focused node (the rows of a table), else the nearest box
    /// around it that still can. With no such box, as with the focus in a toolbar or nowhere, it is the largest one
    /// in sight, of the dialog when one is open.
    pub(crate) fn scroll_by_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some(turn) = Turn::of(key).filter(|_| modifiers == Modifiers::NONE) else {
            return Ok(KeyOutcome::Ignored);
        };
        let along_line = matches!(turn.reach, Reach::Line | Reach::End);
        // The key is one of the field's or of the row's, also where the caret or the list is at its end.
        let kept = self.focused_role().is_some_and(|role| {
            let typed_in = role.holds_caret() && role != Role::SelectableText;
            (typed_in && along_line) || list_role(role, key).is_some()
        });
        if kept {
            return Ok(KeyOutcome::Ignored);
        }
        let focus = self.runtime.ui().focus.clone();
        let boxes = boxes_for(self.layout()?, focus.as_ref(), turn);
        for placed in boxes {
            if self.turn(&placed, turn)? {
                self.dirty.add(Reason::Keyboard);
                return Ok(KeyOutcome::Scrolled(placed.key));
            }
        }
        Ok(KeyOutcome::Ignored)
    }

    /// Moves `key` by the page towards `side`; whether it moved.
    pub(crate) fn turn_page(&mut self, key: &NodeKey, side: Side) -> Result<bool, HarnessError> {
        let Some(placed) = self.layout()?.get(key).cloned() else {
            return Ok(false);
        };
        self.turn(&placed, Turn::page(side))
    }

    fn turn(&mut self, placed: &NodeLayout, turn: Turn) -> Result<bool, HarnessError> {
        let page = self.runtime.node().find(&placed.key).and_then(|node| match node.pan {
            Pan::ScrollPages(page) if page > 0.0 => Some(page),
            _ => None,
        });
        let range = placed.scroll_range();
        self.ground(&placed.key);
        let moved = self.scroll_if_moves(&placed.key, turn.by(placed, page), (range.width, range.height))?;
        Ok(moved.is_some())
    }
}

fn boxes_for(layout: &Layout, focus: Option<&NodeKey>, turn: Turn) -> Vec<NodeLayout> {
    let scrolls = |placed: &&NodeLayout| placed.visible && turn.range(placed) > 0.0;
    let area = |placed: &NodeLayout| {
        let seen = placed
            .clip
            .map_or(placed.rect, |clip| clip.intersect(placed.rect).unwrap_or_default());
        seen.width.max(0.0) * seen.height.max(0.0)
    };
    let largest = |boxes: &mut dyn Iterator<Item = &NodeLayout>| {
        boxes
            .filter(|placed| area(placed) > 0.0)
            .max_by(|a, b| area(a).total_cmp(&area(b)))
            .cloned()
    };
    let parent_of = |placed: &NodeLayout| placed.parent.and_then(|index| layout.nodes().get(index));
    if let Some(focused) = focus.and_then(|focus| layout.get(focus)) {
        let around = std::iter::successors(Some(focused), |placed| parent_of(placed))
            .take_while(|placed| placed.layer == focused.layer)
            .filter(scrolls);
        let inside = |placed: &&NodeLayout| {
            placed.layer == focused.layer
                && std::iter::successors(parent_of(placed), |placed| parent_of(placed))
                    .any(|around| around.index == focused.index)
        };
        let mut boxes: Vec<NodeLayout> = around.cloned().collect();
        let within = largest(&mut layout.scrolling().filter(scrolls).filter(inside));
        boxes.splice(0..0, within);
        if !boxes.is_empty() {
            return boxes;
        }
    }
    let modal = layout
        .nodes()
        .iter()
        .any(|placed| placed.visible && placed.layer == Layer::Modal);
    let top = if modal { Layer::Modal } else { Layer::Base };
    largest(&mut layout.scrolling().filter(scrolls).filter(|placed| placed.layer == top))
        .into_iter()
        .collect()
}
