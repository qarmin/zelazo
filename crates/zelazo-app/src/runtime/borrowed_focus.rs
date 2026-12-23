//! An open menu or modal borrows the focus: when it closes, the focus goes back to what had it before, so the keys go
//! on where the user was.

use zelazo_ir::{Layer, Node, NodeKey, Role};

use super::Runtime;
use crate::{App, ui::Borrowed};

impl<A: App> Runtime<A> {
    /// The focus is about to go from `from` to `to`.
    pub(super) fn note_borrowed_focus(&mut self, from: Option<&NodeKey>, visible: bool, to: &NodeKey) {
        let to_chain = borrowers(&self.built.node, to);
        self.ui
            .borrowed
            .retain(|borrowed| to_chain.iter().any(|(key, _)| *key == borrowed.by));
        let (Some((by, menu)), Some(from)) = (to_chain.into_iter().next_back(), from) else {
            return;
        };
        let inside = borrowers(&self.built.node, from).iter().any(|(key, _)| *key == by);
        if inside || self.ui.borrowed.iter().any(|borrowed| borrowed.by == by) {
            return;
        }
        self.ui.borrowed.push(Borrowed {
            key: from.clone(),
            visible,
            by,
            menu,
        });
    }

    /// The open `modal` covers the node with the focus and has none to give it to: nothing has it until the modal closes.
    pub fn lend_focus(&mut self, modal: &NodeKey) {
        let (lender, visible) = (self.ui.focus.clone(), self.ui.focus_visible);
        self.blur();
        if let Some(key) = lender {
            self.ui.borrowed.push(Borrowed {
                key,
                visible,
                by: modal.clone(),
                menu: false,
            });
        }
    }

    /// Nothing has the focus: if the menu or modal that borrowed it closed, maybe with others over it, it goes back. While
    /// that one is still open (a part of it left or was disabled) the focus never goes behind it.
    pub(super) fn give_focus_back(&mut self) {
        while let Some(before) = self
            .ui
            .borrowed
            .pop_if(|borrowed| self.built.node.find(&borrowed.by).is_none())
        {
            if self.built.node.find(&before.key).is_none() {
                continue;
            }
            // Disabled since then, it leaves the focus nowhere.
            drop(if before.visible {
                self.focus(&before.key)
            } else {
                self.focus_by_pointer(&before.key)
            });
            return;
        }
    }
}

/// The menus and modals `key` is in, the outermost first, and whether each is a menu.
fn borrowers(root: &Node, key: &NodeKey) -> Vec<(NodeKey, bool)> {
    let lineage = root.lineage(key).into_iter();
    lineage
        .filter_map(|node| {
            let menu = node.role == Role::Menu && node.layer == Layer::Popup;
            (menu || node.layer == Layer::Modal).then(|| (node.key.clone(), menu))
        })
        .collect()
}
