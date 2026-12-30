//! The arrows, Home and End among the focus targets of one kind side by side: the rows of a list, tabs, radio
//! buttons, the items of a menu. A tab, a radio button or a row is chosen as the focus reaches it; a menu item only
//! when Enter or Space presses it. Disabled ones are passed over. Letters go to the row or the menu item whose name starts
//! with them.

use zelazo_app::{AnyMsg, EventData, Key, Modifiers};
use zelazo_behavior::starts_with;
use zelazo_ir::{EventKind, FlexDirection, Layer, Node, NodeKey, Role, TextContent};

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
    Left,
    Right,
}

impl Step {
    /// In a row that runs from the right what comes next is at the left.
    fn among_children_of(self, parent: &Node) -> Self {
        let reversed = parent.layout.direction == FlexDirection::RowReverse;
        match (self, reversed) {
            (Self::Left, false) | (Self::Right, true) => Self::Previous,
            (Self::Left, true) | (Self::Right, false) => Self::Next,
            (step, _) => step,
        }
    }
}

/// What `key` does on a focused node of `role`: which kind of node it moves among and how.
pub(crate) fn list_role(role: Role, key: Key) -> Option<(Role, Moving, Step)> {
    let step = match key {
        Key::Up => Step::Previous,
        Key::Down => Step::Next,
        Key::Left => Step::Left,
        Key::Right => Step::Right,
        Key::Home => Step::First,
        Key::End => Step::Last,
        _ => return None,
    };
    let across = matches!(key, Key::Left | Key::Right);
    let along = matches!(key, Key::Up | Key::Down);
    match role {
        Role::ColumnHeader if !along => Some((role, Moving::OnlyFocus, step)),
        Role::RadioButton => Some((role, Moving::Selects, step)),
        Role::Tab if !along => Some((role, Moving::Selects, step)),
        Role::MenuItem if !across => Some((role, Moving::OnlyFocus, step)),
        Role::ListItem if !across => Some((role, Moving::Selects, step)),
        _ => None,
    }
}

/// The item `key` enters an open menu at: the first for Down, Home and Tab, the last for Up, End and Shift+Tab.
pub(crate) fn entry(menu: &Node, key: Key, shift: bool) -> Option<NodeKey> {
    let usable = |item: &&Node| item.role == Role::MenuItem && !item.state.disabled;
    let item = match key {
        Key::Tab if shift => menu.children.iter().rev().find(usable),
        Key::Down | Key::Home | Key::Tab => menu.children.iter().find(usable),
        Key::Up | Key::End => menu.children.iter().rev().find(usable),
        _ => None,
    };
    item.map(|item| item.key.clone())
}

/// The children of the node that has a child with this key.
pub(crate) fn siblings_of<'a>(root: &'a Node, key: &NodeKey) -> Option<&'a [Node]> {
    parent_of(root, key).map(|parent| parent.children.as_slice())
}

fn parent_of<'a>(root: &'a Node, key: &NodeKey) -> Option<&'a Node> {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.children.iter().any(|child| child.key == *key) {
            return Some(node);
        }
        stack.extend(node.children.iter());
    }
    None
}

/// The usable one of `rows` that `step` leads to from the one at `position`, unless it is that one.
pub(crate) fn step_among<T>(rows: &[T], position: usize, step: Step, usable: impl Fn(&T) -> bool) -> Option<&T> {
    let usable = |row: &&T| usable(row);
    match step {
        Step::Previous | Step::Left => rows.get(..position)?.iter().rev().find(usable),
        Step::Next | Step::Right => rows.get(position + 1..)?.iter().find(usable),
        Step::First => rows.get(..position)?.iter().find(usable),
        Step::Last => rows.get(position + 1..)?.iter().rev().find(usable),
    }
}

impl HarnessCore {
    /// The item a key goes to in the menu open over everything else, while the focus is still outside it (a menu
    /// opened by the pointer or the menu key): the keys belong to the menu, not to what it covers.
    pub(crate) fn menu_entry(&self, key: Key, shift: bool) -> Option<NodeKey> {
        entry(self.menu_without_focus()?, key, shift)
    }

    /// The menu open over everything else, while the focus is still outside it.
    pub(crate) fn open_menu(&self) -> Option<NodeKey> {
        self.menu_without_focus().map(|menu| menu.key.clone())
    }

    fn menu_without_focus(&self) -> Option<&Node> {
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
        Some(menu)
    }

    pub(crate) fn move_in_list(
        &mut self,
        (role, moving, step): (Role, Moving, Step),
    ) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, _)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        match self.neighbour(&focus, role, step) {
            Some(target) => self.go_to_listed(target, moving),
            None => Ok(KeyOutcome::Ignored),
        }
    }

    /// The usable node of `role` that `step` leads to from its sibling `from`.
    pub(crate) fn neighbour(&self, from: &NodeKey, role: Role, step: Step) -> Option<NodeKey> {
        let parent = parent_of(self.runtime.node(), from)?;
        let (rows, step) = (&parent.children, step.among_children_of(parent));
        if role == Role::ColumnHeader {
            return self.title_beside(from, step);
        }
        let position = rows.iter().position(|row| row.key == *from)?;
        let usable = |row: &Node| row.role == role && !row.state.disabled;
        step_among(rows, position, step, usable).map(|row| row.key.clone())
    }

    /// The kind of rows letters look for: the one with the focus, when no modifier makes the letter a shortcut.
    pub(crate) fn typed_role(&self, modifiers: Modifiers) -> Option<(Role, Moving)> {
        if modifiers.ctrl || modifiers.alt || modifiers.meta {
            return None;
        }
        match self.focused_role()? {
            role @ Role::MenuItem => Some((role, Moving::OnlyFocus)),
            role @ Role::ListItem => Some((role, Moving::Selects)),
            _ => None,
        }
    }

    pub(crate) fn type_in_list(
        &mut self,
        letter: char,
        (role, moving): (Role, Moving),
    ) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, _)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        let now_ms = self.runtime.clock().now_ms();
        let Some(rows) = siblings_of(self.runtime.node(), &focus) else {
            return Ok(KeyOutcome::Ignored);
        };
        let current = rows.iter().position(|row| row.key == focus);
        let starts = |row: usize, typed: &str| {
            rows.get(row).is_some_and(|row| {
                let named = |name: &TextContent| matches!(name, TextContent::Literal(name) if starts_with(name, typed));
                row.role == role && !row.state.disabled && row.name.as_ref().is_some_and(named)
            })
        };
        let found = self.type_ahead.letter(letter, now_ms, rows.len(), current, starts);
        match found.and_then(|row| rows.get(row)).map(|row| row.key.clone()) {
            Some(target) if target != focus => self.go_to_listed(target, moving),
            _ => Ok(KeyOutcome::Ignored),
        }
    }

    fn go_to_listed(&mut self, target: NodeKey, moving: Moving) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        self.runtime.focus(&target)?;
        if moving == Moving::Selects && self.runtime.handles(&target, EventKind::Press) {
            return Ok(KeyOutcome::Message(self.dispatch(&target, &EventData::Press)?));
        }
        Ok(KeyOutcome::FocusMoved(target))
    }
}
