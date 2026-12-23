//! An open menu borrows the focus: when it closes, the focus goes back to what had it before, so the keys go on where
//! the user was.

use zelazo_ir::{Layer, Node, NodeKey, Role};

use super::Runtime;
use crate::{App, ui::BeforeMenu};

impl<A: App> Runtime<A> {
    /// The focus is about to go from `from` to `to`.
    pub(super) fn note_menu_focus(&mut self, from: Option<&NodeKey>, visible: bool, to: &NodeKey) {
        if !in_menu(&self.built.node, to) {
            self.ui.before_menu = None;
        } else if let Some(from) = from.filter(|from| !in_menu(&self.built.node, from)) {
            self.ui.before_menu = Some(BeforeMenu {
                key: from.clone(),
                visible,
            });
        }
    }

    /// The node with the focus is gone from the view.
    pub(super) fn focus_back_from_menu(&mut self) {
        let Some(before) = self.ui.before_menu.take() else {
            return;
        };
        // Gone or disabled since then, it leaves the focus nowhere.
        drop(if before.visible {
            self.focus(&before.key)
        } else {
            self.focus_by_pointer(&before.key)
        });
    }
}

fn in_menu(root: &Node, key: &NodeKey) -> bool {
    let mut stack = vec![(root, false)];
    while let Some((node, inside)) = stack.pop() {
        let inside = inside || (node.role == Role::Menu && node.layer == Layer::Popup);
        if node.key == *key {
            return inside;
        }
        stack.extend(node.children.iter().map(|child| (child, inside)));
    }
    false
}
