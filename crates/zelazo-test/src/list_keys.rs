//! The arrows, Home and End among the focus targets of one kind side by side: the rows of a list, tabs, radio
//! buttons, the items of a menu. A tab, a radio button or a row is chosen as the focus reaches it; a menu item only
//! when Enter or Space presses it. Disabled ones are passed over.

use zelazo_app::{AnyMsg, EventData, Key};
use zelazo_ir::{EventKind, Layer, Node, NodeKey, Role};

use crate::{HarnessError, harness::HarnessCore, input::KeyOutcome};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moving {
    Selects,
    OnlyFocus,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Previous,
    Next,
    First,
    Last,
}

/// What `key` does on a focused node of `role`: which kind of node it moves among and how.
pub(crate) fn list_role(role: Role, key: Key) -> Option<(Role, Moving, Step)> {
    let step = match key {
        Key::Up | Key::Left => Step::Previous,
        Key::Down | Key::Right => Step::Next,
        Key::Home => Step::First,
        Key::End => Step::Last,
        _ => return None,
    };
    let across = matches!(key, Key::Left | Key::Right);
    let along = matches!(key, Key::Up | Key::Down);
    match role {
        Role::RadioButton => Some((role, Moving::Selects, step)),
        Role::Tab if !along => Some((role, Moving::Selects, step)),
        Role::MenuItem if !across => Some((role, Moving::OnlyFocus, step)),
        Role::ListItem if !across => Some((role, Moving::Selects, step)),
        _ => None,
    }
}

/// The item `key` enters an open menu at: the first for Down and Home, the last for Up and End.
fn entry(menu: &Node, key: Key) -> Option<NodeKey> {
    let usable = |item: &&Node| item.role == Role::MenuItem && !item.state.disabled;
    let item = match key {
        Key::Down | Key::Home => menu.children.iter().find(usable),
        Key::Up | Key::End => menu.children.iter().rev().find(usable),
        _ => None,
    };
    item.map(|item| item.key.clone())
}

/// The children of the node that has a child with this key.
pub(crate) fn siblings_of<'a>(root: &'a Node, key: &NodeKey) -> Option<&'a [Node]> {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.children.iter().any(|child| child.key == *key) {
            return Some(&node.children);
        }
        stack.extend(node.children.iter());
    }
    None
}

impl HarnessCore {
    /// The item a key goes to in the menu open over everything else, while the focus is still outside it (a menu
    /// opened by the pointer or the menu key): the keys belong to the menu, not to what it covers.
    pub(crate) fn menu_entry(&self, key: Key) -> Option<NodeKey> {
        let mut top: Option<&Node> = None;
        self.runtime.node().visit_indexed(|node, _| {
            if matches!(node.layer, Layer::Popup | Layer::Modal) {
                top = Some(node);
            }
        });
        let menu = top.filter(|top| top.role == Role::Menu)?;
        let focus = self.runtime.ui().focus.as_ref();
        if focus.is_some_and(|focus| menu.find(focus).is_some()) {
            return None;
        }
        entry(menu, key)
    }

    pub(crate) fn move_in_list(
        &mut self,
        (role, moving, step): (Role, Moving, Step),
    ) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, _)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        let root = self.runtime.node();
        let Some(rows) = siblings_of(root, &focus) else {
            return Ok(KeyOutcome::Ignored);
        };
        let Some(position) = rows.iter().position(|row| row.key == focus) else {
            return Ok(KeyOutcome::Ignored);
        };
        let usable = |row: &&Node| row.role == role && !row.state.disabled;
        let target = match step {
            Step::Previous => rows.get(..position).and_then(|before| before.iter().rev().find(usable)),
            Step::Next => rows.get(position + 1..).and_then(|after| after.iter().find(usable)),
            Step::First => rows.iter().find(usable),
            Step::Last => rows.iter().rev().find(usable),
        };
        let Some(target) = target.map(|row| row.key.clone()).filter(|target| *target != focus) else {
            return Ok(KeyOutcome::Ignored);
        };
        self.runtime.focus(&target)?;
        if moving == Moving::Selects && self.runtime.handles(&target, EventKind::Press) {
            return Ok(KeyOutcome::Message(self.dispatch(&target, &EventData::Press)?));
        }
        Ok(KeyOutcome::FocusMoved(target))
    }
}
