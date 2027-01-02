//! Left and Right in a plain text field with right-to-left letters: by one place the way the key points, by a word
//! along the direction the text runs in.

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{Sideways, TurningText, byte_to_char, char_to_byte};
use zelazo_ir::{NodeKey, Value, WritingDirection};
use zelazo_text::base_direction;

use crate::{HarnessError, area::direction_of, harness::HarnessCore, pointer::first_text};

/// What an arrow key does in a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turned {
    /// The caret goes to this byte.
    Caret(usize),
    /// What the key that is pressed, or its opposite, does in a text that runs from the left.
    Key(Key),
}

pub(crate) fn mirrored(key: Key) -> Key {
    match key {
        Key::Left => Key::Right,
        Key::Right => Key::Left,
        Key::Home => Key::End,
        Key::End => Key::Home,
        other => other,
    }
}

impl HarnessCore {
    pub(crate) fn step_in_turning(
        &mut self,
        field: &NodeKey,
        key: Key,
        modifiers: Modifiers,
    ) -> Result<Turned, HarnessError> {
        let side = match key {
            Key::Left => Sideways::Left,
            Key::Right => Sideways::Right,
            _ => return Ok(Turned::Key(key)),
        };
        let Some((value, text)) = self.turning_text(field)? else {
            return Ok(Turned::Key(key));
        };
        if modifiers.ctrl {
            let from_right = text.base() == WritingDirection::Rtl;
            return Ok(Turned::Key(if from_right { mirrored(key) } else { key }));
        }
        let cursor = self.runtime.ui().text.get(field);
        let (caret, anchor) = cursor.map_or((value.len(), value.len()), |cursor| (cursor.caret, cursor.anchor));
        let (caret, anchor) = (byte_to_char(&value, caret), byte_to_char(&value, anchor));
        let target = if caret == anchor || modifiers.shift {
            text.step(caret, side).unwrap_or(caret)
        } else {
            text.end_of(&(caret.min(anchor)..caret.max(anchor)), side)
        };
        Ok(Turned::Caret(char_to_byte(&value, target)))
    }

    /// Whether the focused field holds a text with right-to-left letters that runs from the right.
    pub(crate) fn focused_runs_from_right(&self) -> bool {
        let Some((focus, true)) = self.focused() else {
            return false;
        };
        let root = self.runtime.node();
        match root.find(&focus).map(|node| &node.state.value) {
            Some(Some(Value::Text(value))) if zelazo_ir::has_right_to_left(value) => {
                base_direction(value, direction_of(root, &focus)) == WritingDirection::Rtl
            }
            _ => false,
        }
    }

    /// The value of a plain text field that shows right-to-left letters, and its carets.
    fn turning_text(&mut self, key: &NodeKey) -> Result<Option<(String, TurningText)>, HarnessError> {
        let Some(field) = self.runtime.node().find(key) else {
            return Ok(None);
        };
        let Some(Value::Text(value)) = field.state.value.clone() else {
            return Ok(None);
        };
        // A masked password shows glyphs of its own, which run from the left.
        let text_key = match first_text(field) {
            Some((text_key, _, shown)) if shown == value && zelazo_ir::has_right_to_left(&value) => text_key,
            _ => return Ok(None),
        };
        if let Some(wrapped) = self.wrapped(key)? {
            return Ok(wrapped.turning().map(|text| (value, text)));
        }
        let Some(typography) = self.typography_of_text(&text_key) else {
            return Ok(None);
        };
        let direction = direction_of(self.runtime.node(), &text_key);
        let offsets = (self.text).with(|engine| engine.caret_offsets(&value, &typography, direction));
        let places = offsets.iter().map(|x| (*x, 0));
        let text = TurningText::new(&value, places, base_direction(&value, direction));
        Ok(text.map(|text| (value, text)))
    }
}
