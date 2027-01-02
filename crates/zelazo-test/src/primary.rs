//! The primary selection of X11 and Wayland: text selected in a field by the pointer or the keys is offered to every
//! window of the desktop, and a middle click in a field puts it there, next to the clipboard and not in its way.

use zelazo_app::{EventData, Modifiers, PointerButton};
use zelazo_ir::{EventKind, InputMode, Node, NodeKey, Role};

use crate::{HarnessError, harness::HarnessCore};

/// Whether the field holds a secret: what it holds never leaves it through a selection or the clipboard.
pub(crate) fn is_secret(node: &Node) -> bool {
    node.input_mode == InputMode::Password
}

impl HarnessCore {
    /// The focused field offers what is selected in it. A selection the user did not make (Tab into a field takes its
    /// text) is not offered: it would replace what was selected on purpose elsewhere.
    pub(crate) fn offer_selection(&mut self) {
        let Some(text) = self.selected_in_focus() else {
            return;
        };
        self.runtime.platform().set_primary_selection(&text);
    }

    fn selected_in_focus(&self) -> Option<String> {
        let (key, true) = self.focused()? else {
            return None;
        };
        let node = self.runtime.node().find(&key).filter(|node| !is_secret(node))?;
        let Some(zelazo_ir::Value::Text(value)) = &node.state.value else {
            return None;
        };
        let cursor = self.runtime.ui().text.get(&key)?;
        let range = cursor.caret.min(cursor.anchor)..cursor.caret.max(cursor.anchor);
        value.get(range).filter(|text| !text.is_empty()).map(str::to_owned)
    }

    /// A middle click in a field: the caret goes there and the primary selection is typed; whether it is. Nothing happens in a field
    /// that takes no text, or when nothing is selected anywhere.
    pub(crate) fn paste_selection(&mut self, key: &NodeKey, point: zelazo_layout::Point) -> Result<bool, HarnessError> {
        if self.edits_its_own_text(key) {
            return self.paste_into_editor(key, point);
        }
        let takes_text = self
            .runtime
            .node()
            .find(key)
            .is_some_and(|node| !node.state.disabled && !node.state.read_only);
        if !takes_text || self.text_caret_at(key, point)?.is_none() {
            return Ok(false);
        }
        let reading = self.runtime.platform().read_primary_selection();
        let text = self.read_soon(reading, key);
        if text.is_none() && self.late_paste.is_none() {
            return Ok(false);
        }
        self.ime_finish()?;
        self.place_text_caret(key, point, false, 1)?;
        self.runtime.focus_by_pointer(key)?;
        if let Some(text) = text {
            self.paste(key, text)?;
        }
        Ok(true)
    }

    /// A text field that keeps its text and caret in the application, such as a code editor.
    fn edits_its_own_text(&self, key: &NodeKey) -> bool {
        let node = self.runtime.node().find(key);
        node.is_some_and(|node| node.role == Role::TextArea && node.state.value.is_none())
            && self.runtime.handles(key, EventKind::Text)
    }

    /// The same for such a field: it hears a press where the pointer is, which puts its caret there, and the text.
    fn paste_into_editor(&mut self, key: &NodeKey, point: zelazo_layout::Point) -> Result<bool, HarnessError> {
        let node = self.runtime.node().find(key);
        if node.is_none_or(|node| node.state.disabled || node.state.read_only) {
            return Ok(false);
        }
        let reading = self.runtime.platform().read_primary_selection();
        let text = self.read_soon(reading, key);
        if text.is_none() && self.late_paste.is_none() {
            return Ok(false);
        }
        self.ime_finish()?;
        self.runtime.focus_by_pointer(key)?;
        if self.runtime.handles(key, EventKind::PointerDown) {
            self.send_side_press(
                key,
                point,
                PointerButton::Primary,
                Modifiers::NONE,
                EventData::PointerDown,
            )?;
        }
        if let Some(text) = text {
            self.type_into(key, &text)?;
        }
        Ok(true)
    }

    /// The text selected last in this run, which a middle click pastes; it starts empty and is never the system's.
    pub fn primary_selection(&mut self) -> Option<String> {
        self.runtime.platform().primary_selection()
    }

    /// Selects `text` in another window, as far as this run can tell.
    pub fn set_primary_selection(&mut self, text: &str) {
        self.runtime.platform().set_primary_selection(text);
    }
}
