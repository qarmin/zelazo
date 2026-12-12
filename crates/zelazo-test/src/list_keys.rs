//! The arrows, Home and End among the focus targets of one kind side by side: the rows of a list, tabs, radio
//! buttons, the items of a menu. A tab, a radio button or a row is chosen as the focus reaches it; a menu item only
//! when Enter or Space presses it. Disabled ones are passed over.

use zelazo_app::{AnyMsg, EventData, Key};
use zelazo_ir::{EventKind, Node, NodeKey, Role};

use crate::HarnessError;
use crate::harness::HarnessCore;
use crate::input::KeyOutcome;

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
