//! While a modal is open the keyboard stays inside it. The control that opened it keeps the focus until a key comes;
//! that key first moves the focus to the modal's first focusable node (or nowhere), so no key reaches what the modal
//! covers. When the modal is gone, the next key finds the focus back on that control, as a browser's dialog returns it.

use zelazo_app::Key;
use zelazo_behavior::{focus_order, is_focusable, top_modal};
use zelazo_ir::NodeKey;

use crate::harness::HarnessCore;

/// The open modal and the node that had the focus when the keyboard entered it.
pub(crate) struct Opener {
    modal: NodeKey,
    focus: NodeKey,
}

impl HarnessCore {
    /// Before `key` is handled (`None`: text from the input method): the focus returns from a closed modal or enters
    /// the open one. Tab enters by itself, at the modal's first or last node.
    pub(crate) fn keep_focus_in_modal(&mut self, key: Option<Key>) {
        self.return_focus_from_closed_modal();
        let Some(focus) = self.runtime.ui().focus.clone() else {
            return;
        };
        let root = self.runtime.node();
        let Some(modal) = top_modal(root) else {
            return;
        };
        if modal.find(&focus).is_some() {
            return;
        }
        self.opener = Some(Opener {
            modal: modal.key.clone(),
            focus,
        });
        if key == Some(Key::Tab) {
            return;
        }
        match focus_order(root).into_iter().next() {
            Some(first) => drop(self.runtime.focus(&first)),
            None => self.runtime.blur(),
        }
        self.dirty = true;
    }

    fn return_focus_from_closed_modal(&mut self) {
        let Some(opener) = &self.opener else {
            return;
        };
        let root = self.runtime.node();
        if root.find(&opener.modal).is_some() {
            return;
        }
        let lost = self
            .runtime
            .ui()
            .focus
            .as_ref()
            .is_none_or(|focus| root.find(focus).is_none());
        let back = root
            .find(&opener.focus)
            .filter(|node| is_focusable(node))
            .map(|node| node.key.clone());
        self.opener = None;
        if let (true, Some(back)) = (lost, back) {
            drop(self.runtime.focus(&back));
            self.dirty = true;
        }
    }
}
