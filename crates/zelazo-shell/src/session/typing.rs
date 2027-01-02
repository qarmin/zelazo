//! The pointer goes out of the way of a text that is typed, until the mouse moves again.

use zelazo_app::{App, Key, Modifiers};
use zelazo_ir::Role;

use super::Session;

/// The keys that change a text where the caret is. Enter does in some fields only, and what it opens elsewhere is pointed at.
fn edits(key: Key, modifiers: Modifiers) -> bool {
    let command = (modifiers.ctrl && !modifiers.alt) || modifiers.meta;
    matches!(key, Key::Char(_) | Key::Space | Key::Backspace | Key::Delete) && !command
}

impl<A: App> Session<A> {
    /// Whether typing hides the pointer, as it does by default; Windows has a setting for it.
    pub fn set_typing_hides_pointer(&mut self, hides: bool) {
        self.typing_hides_pointer = hides;
        self.hidden_by_typing &= hides;
    }

    pub(super) fn key_typed(&mut self, key: Key, modifiers: Modifiers) {
        if edits(key, modifiers) {
            self.text_typed();
        }
    }

    /// A text field got a letter, or an input method shows one in it.
    pub(super) fn text_typed(&mut self) {
        let runtime = self.harness().runtime();
        let focus = runtime.ui().focus.as_ref();
        let writes = focus.and_then(|key| runtime.node().find(key)).is_some_and(|node| {
            matches!(node.role, Role::TextInput | Role::TextArea) && !node.state.read_only && !node.state.disabled
        });
        self.hidden_by_typing = writes && self.typing_hides_pointer && self.held.is_none();
    }
}
