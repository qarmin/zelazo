//! While a modal is open the keyboard stays inside it. The control that opened it keeps the focus until a key comes;
//! that key first moves the focus to the modal's first focusable node (or nowhere), so no key reaches what the modal
//! covers. When the modal is gone, the runtime gives the focus back to that control, as a browser's dialog returns it.

use zelazo_app::Key;
use zelazo_behavior::{focus_order, top_modal};
use zelazo_ir::{NodeKey, Role};

use crate::{cause::Reason, harness::HarnessCore};

impl HarnessCore {
    /// Before `key` is handled (`None`: text from the input method): the focus enters the open modal. Tab enters by
    /// itself, at the modal's first or last node.
    pub(crate) fn keep_focus_in_modal(&mut self, key: Option<Key>) {
        if key == Some(Key::Tab) {
            return;
        }
        let Some(modal) = self.covering_modal() else {
            return;
        };
        match focus_order(self.runtime.node()).into_iter().next() {
            Some(first) => drop(self.runtime.focus(&first)),
            None => self.runtime.lend_focus(&modal),
        }
        self.dirty.add(Reason::Keyboard);
    }

    /// The open modal, when the node with the focus is not in it. A menu over a dialog is none: what it acts on keeps the
    /// focus until a key goes into the menu, as with every other menu.
    pub(crate) fn covering_modal(&self) -> Option<NodeKey> {
        let focus = self.runtime.ui().focus.as_ref()?;
        let modal = top_modal(self.runtime.node()).filter(|modal| modal.role != Role::Menu)?;
        modal.find(focus).is_none().then(|| modal.key.clone())
    }
}
