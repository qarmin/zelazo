//! Selected text dragged to another place of its field or into another field: moved, or copied with Ctrl held (Option on
//! a Mac) and out of a text that cannot be changed.

use std::ops::Range;

use zelazo_behavior::{TextField, byte_to_char};
use zelazo_ir::{Cursor, Node, NodeKey, Role, Value};
use zelazo_layout::Point;

use crate::{
    HarnessError, area::direction_of, cause::Reason, harness::HarnessCore, pointer::first_text, primary::is_secret,
    undo::EditKind,
};

/// How far a press on selected text goes before it takes the text along: a hand that shakes still clicks.
const SLOP: f32 = 4.0;

/// A press on the selected text of a field.
pub(crate) struct TextMove {
    from: NodeKey,
    start: Point,
    moving: bool,
}

/// A text field whose text the user can change.
fn takes_text(node: &Node) -> bool {
    matches!(node.role, Role::TextInput | Role::TextArea)
        && matches!(node.state.value, Some(Value::Text(_)))
        && !node.state.disabled
        && !node.state.read_only
}

impl HarnessCore {
    /// A press of the pointer on the selected text of the focused field keeps the selection, as a drag from there takes
    /// the text along; whether it is such a press.
    pub(crate) fn text_move_start(&mut self, key: &NodeKey, point: Point) -> Result<bool, HarnessError> {
        // A selection is drawn in the focused field only, and a finger drags the handles of one.
        if self.drag_scroll || self.runtime.ui().focus.as_ref() != Some(key) || !self.is_over_selection(key, point)? {
            return Ok(false);
        }
        self.text_move = Some(TextMove {
            from: key.clone(),
            start: point,
            moving: false,
        });
        Ok(true)
    }

    /// Whether selected letters of the plain text field `key`, which is no secret, are under `point`.
    fn is_over_selection(&mut self, key: &NodeKey, point: Point) -> Result<bool, HarnessError> {
        let Some(field) = self.runtime.node().find(key) else {
            return Ok(false);
        };
        let (true, false, Some(Value::Text(value))) = (field.role.holds_caret(), is_secret(field), &field.state.value)
        else {
            return Ok(false);
        };
        let Some(cursor) = self
            .runtime
            .ui()
            .text
            .get(key)
            .filter(|cursor| cursor.caret != cursor.anchor)
        else {
            return Ok(false);
        };
        let chars =
            byte_to_char(value, cursor.caret.min(cursor.anchor))..byte_to_char(value, cursor.caret.max(cursor.anchor));
        let (value, text_key) = (value.clone(), first_text(field).map(|(key, ..)| key));
        if let Some(wrapped) = self.wrapped(key)? {
            return Ok(self.text.with(|engine| wrapped.covers(engine, &chars, point)));
        }
        let Some((typography, text_key)) = text_key.and_then(|key| Some((self.typography_of_text(&key)?, key))) else {
            return Ok(false);
        };
        let direction = direction_of(self.runtime.node(), &text_key);
        let Some(left) = self.layout()?.get(&text_key).map(|placed| placed.rect.x) else {
            return Ok(false);
        };
        let spans = self
            .text
            .with(|engine| engine.selected_spans(&value, &typography, &chars, None, direction));
        let x = point.x - left;
        Ok(spans.iter().any(|span| (span.left..span.right).contains(&x)))
    }

    /// Selected text is on its way to another place.
    pub(crate) fn moves_text(&self) -> bool {
        self.text_move.as_ref().is_some_and(|text| text.moving)
    }

    pub(crate) fn text_move_cursor(&self) -> Option<Cursor> {
        let text = self.text_move.as_ref().filter(|text| text.moving)?;
        Some(match &self.runtime.ui().text_drop {
            None => Cursor::NotAllowed,
            Some(_) if self.copies_text(&text.from) => Cursor::Copy,
            Some(_) => Cursor::Move,
        })
    }

    /// Whether the text stays where it is dragged from too.
    fn copies_text(&self, from: &NodeKey) -> bool {
        let held = self.held_modifiers;
        let asked = if self.apple_keys { held.alt } else { held.ctrl };
        asked || !self.runtime.node().find(from).is_some_and(takes_text)
    }

    /// The pointer moved with the button down; whether the press was on selected text, which selects nothing then.
    pub(crate) fn text_move_to(&mut self, point: Point) -> Result<bool, HarnessError> {
        let Some(text) = &mut self.text_move else {
            return Ok(false);
        };
        text.moving |= (point.x - text.start.x).hypot(point.y - text.start.y) >= SLOP;
        if !text.moving {
            return Ok(true);
        }
        let from = text.from.clone();
        let (at, over) = match self.field_under(point) {
            Some(field) => (self.text_drop_in(&from, &field, point)?, Some(field)),
            None => (None, None),
        };
        self.runtime.ui_mut().text_drop = at;
        if over.as_ref() == Some(&from) {
            self.watch_edges(&from);
        } else {
            self.edge_scroll = None;
        }
        self.dirty.add(Reason::Pointer);
        self.runtime.sync_view();
        Ok(true)
    }

    /// The text field at the point that the user can write in.
    fn field_under(&mut self, point: Point) -> Option<NodeKey> {
        let top = self
            .layout()
            .ok()?
            .hit_chain(point)
            .first()
            .map(|top| top.key.clone())?;
        let line = self.lineage(&top);
        line.into_iter()
            .rfind(|node| takes_text(node))
            .map(|node| node.key.clone())
    }

    /// Where in `field` the text of `from` would go; `None` where it would change nothing.
    fn text_drop_in(
        &mut self,
        from: &NodeKey,
        field: &NodeKey,
        point: Point,
    ) -> Result<Option<(NodeKey, usize)>, HarnessError> {
        let point = self.on_shown_line(field, point)?;
        let Some((_, at)) = self.text_caret_at(field, point)? else {
            return Ok(None);
        };
        let own = (field == from).then(|| self.selected_range(from)).flatten();
        let stays = own.is_some_and(|own| {
            if self.copies_text(from) {
                own.start < at && at < own.end
            } else {
                (own.start..=own.end).contains(&at)
            }
        });
        Ok((!stays).then(|| (field.clone(), at)))
    }

    fn selected_range(&self, key: &NodeKey) -> Option<Range<usize>> {
        let cursor = self.runtime.ui().text.get(key)?;
        let range = cursor.caret.min(cursor.anchor)..cursor.caret.max(cursor.anchor);
        (!range.is_empty()).then_some(range)
    }

    /// The button went up at `point`; whether text was dragged there, so the release is no click. One that stayed on the
    /// selected text puts the caret there, as a press elsewhere did at once.
    pub(crate) fn text_move_end(&mut self, point: Option<Point>) -> Result<bool, HarnessError> {
        if let Some(point) = point.filter(|_| self.moves_text()) {
            self.text_move_to(point)?;
        }
        let Some(text) = self.text_move.take() else {
            return Ok(false);
        };
        if !text.moving {
            self.place_text_caret(&text.from, text.start, false, 1)?;
            return Ok(false);
        }
        if let Some((to, at)) = self.runtime.ui_mut().text_drop.take() {
            self.drop_text(&text.from, &to, at)?;
        }
        self.dirty.add(Reason::Pointer);
        self.runtime.sync_view();
        Ok(true)
    }

    fn drop_text(&mut self, from: &NodeKey, to: &NodeKey, at: usize) -> Result<(), HarnessError> {
        let copies = self.copies_text(from);
        let Some(Value::Text(value)) = self
            .runtime
            .node()
            .find(from)
            .and_then(|node| node.state.value.as_ref())
        else {
            return Ok(());
        };
        let Some(text) = self
            .selected_range(from)
            .and_then(|range| value.get(range))
            .map(str::to_owned)
        else {
            return Ok(());
        };
        if from == to {
            self.edit_text(from, EditKind::Other, |field| {
                let own = field.selection();
                let at = if copies || at <= own.start { at } else { at - own.len() };
                if !copies {
                    field.delete();
                }
                put(field, at, &text)
            })?;
            return Ok(());
        }
        self.runtime.focus_by_pointer(to)?;
        let mut is_whole = false;
        let changed = self.edit_text(to, EditKind::Other, |field| {
            let changed = put(field, at, &text);
            is_whole = letters(field.selected_text()).eq(letters(&text));
            changed
        })?;
        // A field that took only a part of it, or nothing, leaves the text where it was.
        if changed && is_whole && !copies && self.runtime.node().find(from).is_some_and(takes_text) {
            self.edit_text(from, EditKind::Other, |field| {
                field.selected_text() == text && field.delete()
            })?;
        }
        Ok(())
    }

    /// The drag ended without a release; the text stays where it was.
    pub(crate) fn text_move_cancel(&mut self) {
        if self.text_move.take().is_some_and(|text| text.moving) {
            self.runtime.ui_mut().text_drop = None;
            self.dirty.add(Reason::Pointer);
        }
    }
}

/// Inserts `text` at the byte `at` and selects it; whether anything changed.
fn put(field: &mut TextField, at: usize, text: &str) -> bool {
    field.set_caret(at, false);
    let start = field.caret();
    let changed = field.insert(text);
    let end = field.caret();
    field.set_caret(start, false);
    field.set_caret(end, true);
    changed
}

/// Without line breaks, which a field of one line leaves out.
fn letters(text: &str) -> impl Iterator<Item = char> {
    text.chars().filter(|letter| !matches!(letter, '\n' | '\r'))
}
