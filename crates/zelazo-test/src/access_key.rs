//! Alt and a letter: presses the node with that access key, or gives it the focus.

use zelazo_app::{AnyMsg, EventData, Key, Modifiers};
use zelazo_behavior::{access_targets, entry_point, is_pressed_by_access_key};
use zelazo_ir::{EventKind, NodeKey};

use crate::{HarnessError, KeyOutcome, harness::HarnessCore};

impl HarnessCore {
    /// `None` when `key` is no access key of anything shown. Of several nodes with one letter none is pressed: the focus
    /// goes round them, as on Windows and in GTK.
    pub(crate) fn access_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
    ) -> Result<Option<(NodeKey, KeyOutcome<AnyMsg>)>, HarnessError> {
        let Key::Char(letter) = key else { return Ok(None) };
        if modifiers != Modifiers::ALT {
            return Ok(None);
        }
        let targets = access_targets(self.runtime.node(), letter);
        let only = targets.len() == 1;
        let targets: Vec<(NodeKey, bool)> = targets
            .into_iter()
            .map(|node| (node.key.clone(), only && is_pressed_by_access_key(node)))
            .collect();
        let focus = self.runtime.ui().focus.clone();
        let after_focus = targets
            .iter()
            .position(|(target, _)| focus.is_some() && self.focused_by_letter(target) == focus)
            .map_or(0, |at| (at + 1) % targets.len());
        let Some((target, pressed)) = targets.get(after_focus).cloned() else {
            return Ok(None);
        };
        let focused = self.focused_by_letter(&target);
        if let Some(focused) = &focused {
            self.runtime.focus(focused)?;
            self.select_line_field(focused);
        }
        let outcome = match focused {
            Some(focused) if pressed => {
                self.runtime.sync_view();
                match self.enter(&focused)? {
                    KeyOutcome::Ignored => KeyOutcome::FocusMoved(focused),
                    pressed => pressed,
                }
            }
            Some(focused) => KeyOutcome::FocusMoved(focused),
            None if pressed && self.runtime.handles(&target, EventKind::Press) => {
                KeyOutcome::Message(self.dispatch(&target, &EventData::Press)?)
            }
            None => KeyOutcome::Ignored,
        };
        Ok(Some((target, outcome)))
    }

    fn focused_by_letter(&self, key: &NodeKey) -> Option<NodeKey> {
        self.focused_by(key)
            .or_else(|| entry_point(self.runtime.node().find(key)?))
    }

    /// What Enter does on the focused node `key`, which may answer the key itself (the button of a menu) or be pressed.
    fn enter(&mut self, key: &NodeKey) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let data = EventData::Key {
            key: Key::Enter,
            modifiers: Modifiers::NONE,
        };
        if self.runtime.answers(key, EventKind::Key, &data) {
            return Ok(KeyOutcome::Message(self.dispatch(key, &data)?));
        }
        self.activate_focused(Key::Enter)
    }
}
