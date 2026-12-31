use zelazo_app::{Key, Modifiers};
use zelazo_ir::{EventKind, Focusing, Layer, NodeKey, Role};

use crate::{HarnessCore, input::ancestors_and_self};

impl HarnessCore {
    /// The button nearest to a one-line field that Enter in the field presses (`Element::takes_enter`), of what the field
    /// is in and not of the page under a dialog; none when it is disabled.
    pub(crate) fn enter_button(&self, field: &NodeKey) -> Option<NodeKey> {
        let root = self.runtime.node();
        if root.find(field)?.role != Role::TextInput {
            return None;
        }
        let mut found = None;
        for around in ancestors_and_self(root, field) {
            let around = root.find(&around)?;
            around.visit_indexed(|node, _| {
                if node.focusing == Focusing::ByEnter && found.is_none() {
                    found = Some(node);
                }
            });
            if found.is_some() || around.layer != Layer::Base {
                break;
            }
        }
        found
            .filter(|button| !button.state.disabled && button.listens.contains(EventKind::Press))
            .map(|button| button.key.clone())
    }

    /// Whether the focused node is a text field that uses this key itself. The nodes around it do not hear such a key:
    /// a page with `j`, `Delete` or Ctrl+Z of its own would take it from what the user types.
    pub(crate) fn field_takes(&self, key: Key, modifiers: Modifiers) -> bool {
        let Some((focus, true)) = self.focused() else {
            return false;
        };
        if modifiers.alt || modifiers.meta {
            return false;
        }
        let edits = self
            .runtime
            .node()
            .find(&focus)
            .is_some_and(|node| !node.state.read_only);
        match key {
            Key::Char('a' | 'c') if modifiers.ctrl => true,
            Key::Char('v' | 'x' | 'y' | 'z' | 'Y' | 'Z') if modifiers.ctrl => edits,
            Key::Char(_) => edits && !modifiers.ctrl,
            Key::Backspace | Key::Delete => edits,
            Key::Insert => modifiers.ctrl || (modifiers.shift && edits),
            Key::Left | Key::Right | Key::Home | Key::End => {
                modifiers.shift || self.focused_role() != Some(Role::SelectableText)
            }
            _ => self.area_step(key, modifiers).is_some(),
        }
    }
}
