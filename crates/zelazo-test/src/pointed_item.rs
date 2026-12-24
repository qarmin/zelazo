//! The item of an open menu the pointer came to last: the arrows go on from it and Enter picks it, as in every desktop,
//! though the focus stays where it was until then. A focus that followed the pointer would leave a text field whose
//! menu is open and open the way into submenus the pointer only passes.

use zelazo_app::Key;
use zelazo_ir::{FlexDirection, Node, NodeKey, Role};

use crate::{
    HarnessError,
    harness::HarnessCore,
    list_keys::{Step, entry},
};

/// What a key does with the item under the pointer.
enum Meant {
    /// The focus goes to another item.
    GoTo(NodeKey),
    /// The focus goes to the item first, and then the key does what it does there.
    OnItem,
}

/// The first item of the open submenu of `item`.
fn into_submenu(item: &Node) -> Option<NodeKey> {
    let submenu = item.children.iter().find(|child| child.role == Role::Menu)?;
    entry(submenu, Key::Home, false)
}

impl HarnessCore {
    /// The pointer moved onto `target`, or within it.
    pub(crate) fn note_pointed_item(&mut self, target: Option<&NodeKey>) {
        let item = target.filter(|key| self.find_item(key).is_some());
        self.pointed_item = item.cloned();
    }

    fn find_item(&self, key: &NodeKey) -> Option<&Node> {
        let item = self.runtime.node().find(key)?;
        (item.role == Role::MenuItem && !item.state.disabled).then_some(item)
    }

    /// A key while a menu is open: the item it moves the focus to, when the pointer moved after the last key. Without
    /// one the key goes on to the focused node, which may be the item under the pointer now.
    pub(crate) fn key_from_pointed(&mut self, key: Key) -> Result<Option<NodeKey>, HarnessError> {
        let Some(pointed) = self.pointed_item.take() else {
            return Ok(None);
        };
        match self.meant_with(&pointed, key) {
            Some(Meant::GoTo(target)) => {
                self.runtime.focus(&target)?;
                Ok(Some(target))
            }
            Some(Meant::OnItem) => {
                self.runtime.focus_by_pointer(&pointed)?;
                self.runtime.sync_view();
                Ok(None)
            }
            None => Ok(None),
        }
    }

    fn meant_with(&self, pointed: &NodeKey, key: Key) -> Option<Meant> {
        let item = self.find_item(pointed)?;
        let onward = match item.layout.direction {
            FlexDirection::RowReverse => Key::Left,
            _ => Key::Right,
        };
        let step = match key {
            Key::Up => Step::Previous,
            Key::Down => Step::Next,
            Key::Enter | Key::Space => return Some(into_submenu(item).map_or(Meant::OnItem, Meant::GoTo)),
            _ if key == onward && item.state.expanded.is_some() => {
                return Some(into_submenu(item).map_or(Meant::OnItem, Meant::GoTo));
            }
            _ => return None,
        };
        // At the end of the menu the focus goes to the item itself.
        let target = self.neighbour(pointed, Role::MenuItem, step);
        Some(Meant::GoTo(target.unwrap_or_else(|| pointed.clone())))
    }
}
