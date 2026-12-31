//! The titles of the columns of a table: one stop for Tab, walked by the arrows.

use zelazo_ir::{Node, NodeKey, Role};

use crate::is_focusable;

/// The titles in `table` that can hold the keyboard focus, in the order of the tree.
fn focusable_titles(table: &Node) -> Vec<&Node> {
    let mut titles = Vec::new();
    let mut stack = vec![table];
    while let Some(node) = stack.pop() {
        if node.role == Role::ColumnHeader && is_focusable(node) {
            titles.push(node);
        }
        stack.extend(node.children.iter().rev());
    }
    titles
}

/// The title Tab stops at in `table`: the one that has the focus, else the one its rows are sorted by, else the first.
pub(crate) fn title_stop<'a>(table: &'a Node, focus: Option<&NodeKey>) -> Option<&'a NodeKey> {
    let titles = focusable_titles(table);
    let focused = titles.iter().find(|title| Some(&title.key) == focus);
    let sorted = || titles.iter().find(|title| title.state.selected);
    focused.or_else(sorted).or(titles.first()).map(|title| &title.key)
}

/// The table around the title `key`, and its titles that can hold the keyboard focus.
pub fn titles_beside<'a>(root: &'a Node, key: &NodeKey) -> Option<(&'a Node, Vec<&'a Node>)> {
    let mut stack = vec![(root, None)];
    while let Some((node, table)) = stack.pop() {
        if node.key == *key {
            return table.map(|table| (table, focusable_titles(table)));
        }
        let table = if node.role == Role::Table { Some(node) } else { table };
        stack.extend(node.children.iter().map(|child| (child, table)));
    }
    None
}
