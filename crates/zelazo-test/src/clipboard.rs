use zelazo_app::{AnyMsg, ClipboardData, EventData, Key, Modifiers};
use zelazo_behavior::TextField;
use zelazo_ir::{EventKind, NodeKey};

use crate::{HarnessError, harness::HarnessCore, input::KeyOutcome, primary::is_secret, undo::EditKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipboardKey {
    Copy,
    Cut,
    Paste,
}

impl ClipboardKey {
    /// Ctrl+C, X and V, and the older Ctrl+Insert, Shift+Delete and Shift+Insert, which Qt, GTK, browsers and Windows
    /// all still take.
    pub(crate) fn of(key: Key, modifiers: Modifiers) -> Option<Self> {
        if modifiers.alt || modifiers.meta {
            return None;
        }
        match (key, modifiers.ctrl, modifiers.shift) {
            (Key::Char('c') | Key::Insert, true, false) => Some(Self::Copy),
            (Key::Char('x'), true, false) | (Key::Delete, false, true) => Some(Self::Cut),
            (Key::Char('v'), true, false) | (Key::Insert, false, true) => Some(Self::Paste),
            _ => None,
        }
    }
}

impl HarnessCore {
    /// Copy, cut and paste by keys that the focused node did not take itself. A paste is delivered as typed text, so
    /// the pasted text is in the message log; copy and cut work on the selection of a plain text
    /// field that is no secret.
    pub(crate) fn clipboard_key(&mut self, action: ClipboardKey) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, text_field)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        if action == ClipboardKey::Paste {
            let takes_text = text_field || self.runtime.handles(&focus, EventKind::Text);
            let reading = takes_text.then(|| self.runtime.platform().read_clipboard_text());
            return match reading.and_then(|reading| self.read_soon(reading, &focus)) {
                Some(text) => self.paste(&focus, text),
                None => Ok(KeyOutcome::Ignored),
            };
        }
        let secret = self.runtime.node().find(&focus).is_some_and(is_secret);
        if !text_field || secret {
            return Ok(KeyOutcome::Ignored);
        }
        let mut selected = String::new();
        let cut = action == ClipboardKey::Cut;
        let changed = self.edit_text(&focus, EditKind::Other, |field| {
            selected = field.selected_text().to_owned();
            cut && field.has_selection() && TextField::delete(field)
        })?;
        if !changed {
            // Only read: the page stays where the user looks.
            self.memory.caret_watch = None;
        }
        if selected.is_empty() {
            return Ok(KeyOutcome::Ignored);
        }
        self.runtime.platform().set_clipboard_text(&selected);
        Ok(if changed {
            KeyOutcome::Edited
        } else {
            KeyOutcome::Copied
        })
    }

    /// Types `text` into the field `key`, or gives it to the node that takes text itself.
    pub(crate) fn paste(&mut self, key: &NodeKey, text: String) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        if self.runtime.handles(key, EventKind::Text) {
            self.show_caret(key);
            return Ok(KeyOutcome::Message(self.dispatch(key, &EventData::Text(text))?));
        }
        let changed = self.edit_text(key, EditKind::Other, |field| field.insert(&text))?;
        Ok(if changed {
            KeyOutcome::Edited
        } else {
            KeyOutcome::Ignored
        })
    }

    /// The text on the clipboard of this run; it starts empty and is never the system's.
    pub fn clipboard(&mut self) -> Option<String> {
        self.runtime.platform().clipboard_text()
    }

    pub fn set_clipboard(&mut self, text: &str) {
        self.runtime.platform().set_clipboard_text(text);
    }

    /// Puts `bytes` of the MIME type `mime` on this run's clipboard, as an application that copied a picture: what
    /// `Task::read_clipboard_data` reads.
    pub fn set_clipboard_data(&mut self, mime: &str, bytes: Vec<u8>) {
        self.runtime
            .platform()
            .set_clipboard_data(&[ClipboardData::new(mime, bytes)]);
    }

    /// What is on this run's clipboard in the format `mime`, as `Task::copy_data_to_clipboard` put it there.
    pub fn clipboard_data(&mut self, mime: &str) -> Option<Vec<u8>> {
        let data = self.runtime.platform().clipboard_data(&[mime.to_owned()])?;
        Some(data.bytes)
    }
}
