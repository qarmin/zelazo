//! The pointer in a plain text field or text area: a press puts the caret on the nearest char boundary, a double
//! click selects the word and a triple click the line, and a drag after either extends by whole words or lines,
//! the clicked one kept, as egui and Slint do.

use std::ops::Range;

use zelazo_behavior::{char_to_byte, line_width, nearest_boundary, word_range};
use zelazo_ir::{NodeKey, Role, Value, WritingDirection};
use zelazo_layout::Point;

use crate::{
    HarnessError, area::direction_of, cause::Reason, harness::HarnessCore, pointer::first_text, primary::is_secret,
};

/// How far a press on a link goes before it selects the text and is no click any more.
const LINK_SLOP: f32 = 4.0;

/// The unit a drag after a double or triple click selects by, and the one clicked (byte range of the value).
#[derive(Clone, Debug)]
pub(crate) struct TextDrag {
    key: NodeKey,
    unit: Unit,
    clicked: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Word,
    Line,
}

impl Unit {
    fn around(self, value: &str, byte: usize) -> Range<usize> {
        match self {
            Self::Word => word_range(value, byte),
            Self::Line => line_range(value, byte),
        }
    }
}

/// The line of `byte` with its line break; the whole value of a field without breaks.
fn line_range(value: &str, byte: usize) -> Range<usize> {
    let byte = byte.min(value.len());
    let (before, after) = value.split_at(byte);
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let end = after.find('\n').map_or(value.len(), |at| byte + at + 1);
    start..end
}

impl HarnessCore {
    /// The value of a plain text field and the byte of the char boundary nearest to `point` in its shaped text;
    /// `None` when the node is not such a field.
    pub(crate) fn text_caret_at(
        &mut self,
        key: &NodeKey,
        point: Point,
    ) -> Result<Option<(String, usize)>, HarnessError> {
        Ok(self.text_probe(key, point)?.map(|(value, caret, _)| (value, caret)))
    }

    /// `text_caret_at` and whether the point lies past the end of the text of its line, where no word is.
    fn text_probe(&mut self, key: &NodeKey, point: Point) -> Result<Option<(String, usize, bool)>, HarnessError> {
        let Some(field) = self.runtime.node().find(key) else {
            return Ok(None);
        };
        let (true, Some(Value::Text(value))) = (field.role.holds_caret(), field.state.value.clone()) else {
            return Ok(None);
        };
        let Some((text_key, _, shown)) = first_text(field) else {
            return Ok(None);
        };
        // A field may show another glyph for each character (a masked password): carets stand between those.
        let shown = if shown.chars().count() == value.chars().count() {
            shown.to_owned()
        } else {
            value.clone()
        };
        let Some(typography) = self.typography_of_text(&text_key) else {
            return Ok(None);
        };
        let Some(left) = self.layout()?.get(&text_key).map(|placed| placed.rect.x) else {
            return Ok(None);
        };
        let (caret, beyond) = if let Some(wrapped) = self.wrapped(key)? {
            (wrapped.caret_at(point), wrapped.is_beyond(point))
        } else {
            let direction = direction_of(self.runtime.node(), &text_key);
            let offsets = self
                .text
                .with(|engine| engine.caret_offsets(&shown, &typography, direction));
            let beyond = match direction {
                WritingDirection::Ltr => point.x - left > line_width(&offsets),
                WritingDirection::Rtl => point.x < left,
            };
            (char_to_byte(&value, nearest_boundary(&offsets, point.x - left)), beyond)
        };
        Ok(Some((value, caret, beyond)))
    }

    /// A press at a point inside a plain text field puts its caret there; with `extend` the anchor stays, which
    /// selects; a double click takes the word there and a triple click the line. False when the node is not such a
    /// field.
    pub(crate) fn place_text_caret(
        &mut self,
        key: &NodeKey,
        point: Point,
        extend: bool,
        clicks: u8,
    ) -> Result<bool, HarnessError> {
        let Some((value, caret)) = self.text_caret_at(key, point)? else {
            return Ok(false);
        };
        let secret = self.runtime.node().find(key).is_some_and(is_secret);
        let unit = match clicks {
            0 | 1 => None,
            2 => Some(Unit::Word),
            _ => Some(Unit::Line),
        };
        self.text_drag = unit.map(|unit| TextDrag {
            key: key.clone(),
            unit,
            clicked: if secret {
                0..value.len()
            } else {
                unit.around(&value, caret)
            },
        });
        let (caret, anchor) = match (&self.text_drag, self.runtime.ui().text.get(key)) {
            (Some(drag), _) => (drag.clicked.end, drag.clicked.start),
            (None, Some(cursor)) if extend => (caret, cursor.anchor),
            (None, _) => (caret, caret),
        };
        self.runtime.ui_mut().set_caret(key, caret, anchor);
        self.dirty.add(Reason::Pointer);
        Ok(true)
    }

    /// A hold ended on a plain text field, as the long press of a finger does on Android: the word under it gets
    /// selected, unless it lies in the selection already, which stays as it is. False when the node is not such a field.
    pub(crate) fn hold_on_text(&mut self, key: &NodeKey, point: Point) -> Result<bool, HarnessError> {
        let Some((value, caret, beyond)) = self.text_probe(key, point)? else {
            return Ok(false);
        };
        // Held on blank space or past the end, a finger has no word: the caret goes there, as the insertion
        // point of Android's text fields does.
        let on_word = !beyond
            && value
                .get(word_range(&value, caret))
                .is_some_and(|word| !word.trim().is_empty());
        let inside = self.runtime.ui().text.get(key).is_some_and(|cursor| {
            cursor.caret != cursor.anchor
                && (cursor.caret.min(cursor.anchor)..=cursor.caret.max(cursor.anchor)).contains(&caret)
        });
        if !inside {
            self.place_text_caret(key, point, false, if on_word { 2 } else { 1 })?;
        }
        Ok(true)
    }

    /// The pointer moved with the button down from a press in a text field: the selection reaches to the point, by
    /// whole words or lines after a double or triple click.
    /// A drag that began on a link in a text that can be selected, once it is no click of an unsteady hand: the text takes
    /// the press over from where it began. Returns the text.
    pub(crate) fn text_around_link(&mut self, link: &NodeKey, point: Point) -> Result<Option<NodeKey>, HarnessError> {
        // The pointer button only: a finger selects by a hold.
        if self.drag_scroll || self.is_carried(link) {
            return Ok(None);
        }
        let root = self.runtime.node();
        let role = |key: &NodeKey| root.find(key).map(|node| node.role);
        if role(link) != Some(Role::Link) {
            return Ok(None);
        }
        let text = self
            .press_chain
            .iter()
            .find(|key| role(key) == Some(Role::SelectableText));
        let start = self.press_start.as_ref().map(|start| start.at);
        let (Some(text), Some(start)) = (text.cloned(), start) else {
            return Ok(None);
        };
        if (point.x - start.x).hypot(point.y - start.y) < LINK_SLOP {
            return Ok(None);
        }
        self.tracker.hand_over(text.clone());
        self.runtime.hand_over_press(&text);
        self.place_text_caret(&text, start, self.press_modifiers.shift, 1)?;
        self.runtime.focus_by_pointer(&text)?;
        self.sync_pointer();
        Ok(Some(text))
    }

    pub(crate) fn drag_text_caret(&mut self, key: &NodeKey, point: Point) -> Result<bool, HarnessError> {
        let point = self.on_shown_line(key, point)?;
        let Some(drag) = self.text_drag.clone().filter(|drag| drag.key == *key) else {
            return self.place_text_caret(key, point, true, 1);
        };
        let Some((value, caret)) = self.text_caret_at(key, point)? else {
            return Ok(false);
        };
        let reached = drag.unit.around(&value, caret);
        let (caret, anchor) = if caret < drag.clicked.start {
            (reached.start, drag.clicked.end)
        } else {
            (reached.end.max(drag.clicked.end), drag.clicked.start)
        };
        self.runtime.ui_mut().set_caret(key, caret, anchor);
        self.dirty.add(Reason::Pointer);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_what_lies_between_breaks_with_its_own_break() {
        assert_eq!(line_range("one two", 3), 0..7);
        assert_eq!(line_range("a\nbb\nc", 3), 2..5);
        assert_eq!(line_range("a\nbb\nc", 6), 5..6);
        assert_eq!(line_range("a\n", 2), 2..2);
    }
}
