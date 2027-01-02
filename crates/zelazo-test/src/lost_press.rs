//! A press that ends without a release: the pointer is gone, the system took the finger away, Escape takes a drag back.

use zelazo_app::{AnyMsg, EventData, Key};
use zelazo_ir::{EventKind, NodeKey};

use crate::{KeyOutcome, harness::HarnessCore};

impl HarnessCore {
    /// What Escape does while something is dragged; `None` when it is left to the nodes that hear keys.
    pub(crate) fn key_takes_drag_back(&mut self, key: Key) -> Option<KeyOutcome<AnyMsg>> {
        let scrolled = self.end_middle_scroll();
        if key != Key::Escape {
            return None;
        }
        if scrolled {
            return Some(KeyOutcome::Ignored);
        }
        self.keep_press_alive();
        let heard = self
            .dragged_node()
            .is_some_and(|dragged| self.handles(dragged, EventKind::DragCancel));
        if !self.carrying() && !self.moves_text() && !heard && !self.drags_number() {
            return None;
        }
        Some(self.take_press_away().map_or(KeyOutcome::Ignored, KeyOutcome::Message))
    }

    fn dragged_node(&self) -> Option<&NodeKey> {
        self.dragged_by_button()
            .or_else(|| self.tracker.pressed().filter(|_| self.dragged))
    }

    /// See [`HarnessCore::cancel_press`]; the message of the node whose drag this ended.
    pub(crate) fn take_press_away(&mut self) -> Option<AnyMsg> {
        self.pan = None;
        self.drop_late_down();
        self.late_focus = None;
        self.lose_press()
    }

    pub(crate) fn lose_press(&mut self) -> Option<AnyMsg> {
        self.keep_press_alive();
        self.bar_grab = None;
        self.end_middle_scroll();
        let number = self.drags_number();
        let dragged = self.tracker.pressed().filter(|_| self.dragged).cloned();
        self.dragged = false;
        let taken_back = self.lose_held_button();
        self.runtime.release_held(true);
        self.tracker.pointer_leave();
        self.pointer = None;
        self.sync_pointer();
        let told = dragged.and_then(|key| self.tell_if_heard(&key, &EventData::DragCancel).ok().flatten());
        let given_back = number.then(|| self.give_number_back()).flatten();
        told.or(taken_back).or(given_back)
    }
}
