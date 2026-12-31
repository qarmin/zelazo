//! What a reader is told of items: which one of how many, how deep, and which one the keys are at.

use accesskit::Node;
use zelazo_ir::{Extent, NodeKey, Role};
use zelazo_test::{TreeDump, TreeNode};

use super::is_editable_combo;

/// What a reader says of a node among others, in the terms of AccessKit.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Place {
    /// From 0.
    at: Option<usize>,
    count: Option<usize>,
    /// From 0.
    level: Option<usize>,
    many: bool,
}

impl Place {
    pub(super) fn tell(self, node: &mut Node) {
        if let Some(at) = self.at {
            node.set_position_in_set(at);
        }
        if let Some(count) = self.count {
            node.set_size_of_set(count);
        }
        if let Some(level) = self.level {
            node.set_level(level);
        }
        if self.many {
            node.set_multiselectable();
        }
    }
}

/// Whether the items in a node of this role are counted when it does not say how many it has.
const fn counts_items(role: Role) -> bool {
    matches!(
        role,
        Role::List | Role::TabList | Role::Menu | Role::MenuBar | Role::RadioGroup
    )
}

fn is_item_of(item: Role, holder: Role) -> bool {
    match item {
        Role::RadioButton => holder == Role::RadioGroup,
        _ => item.containers().contains(&holder),
    }
}

/// What is around a node: the nearest list, menu and so on, and the place in it that the row it is in was given.
#[derive(Clone, Copy, Default)]
struct Around {
    holder: Option<usize>,
    at: Option<usize>,
}

/// The place of every node of `dump`, in its order.
pub(super) fn places(dump: &TreeDump) -> Vec<Place> {
    let mut places = vec![Place::default(); dump.nodes.len()];
    let mut arounds: Vec<Around> = Vec::with_capacity(dump.nodes.len());
    let mut counted = vec![0usize; dump.nodes.len()];
    for (index, node) in dump.nodes.iter().enumerate() {
        let around = node.parent.and_then(|parent| arounds.get(parent)).copied();
        let around = around.unwrap_or_default();
        let mut place = Place::default();
        let mut at = around.at;
        match node.state.extent.as_deref() {
            Some(&Extent::Item(own)) => (at, place.at) = (Some(own), Some(own)),
            Some(&Extent::Items { count, many }) => (place.count, place.many) = (Some(count), many),
            Some(&Extent::Level(level)) => place.level = Some(level),
            Some(&Extent::Branch { at: own, level }) => {
                (at, place.at, place.level) = (Some(own), Some(own), Some(level));
            }
            _ => {}
        }
        let holder = around
            .holder
            .and_then(|holder| Some((holder, dump.nodes.get(holder)?)))
            .filter(|(_, holder)| is_item_of(node.role, holder.role));
        if let Some((holder, held_by)) = holder.filter(|_| node.visible && place.at.is_none()) {
            let whole = !matches!(held_by.state.extent.as_deref(), Some(Extent::Items { .. }));
            place.at = around.at;
            if whole
                && counts_items(held_by.role)
                && let Some(count) = counted.get_mut(holder)
            {
                place.at = Some(*count);
                *count += 1;
            }
        }
        if let Some(slot) = places.get_mut(index) {
            *slot = place;
        }
        arounds.push(if counts_items(node.role) || node.role == Role::Table {
            Around {
                holder: Some(index),
                at: None,
            }
        } else {
            Around { at, ..around }
        });
    }
    for (place, count) in places.iter_mut().zip(counted).filter(|(_, count)| *count > 0) {
        place.count = Some(count);
    }
    places
}

/// The nodes in the node at `index`, which the dump lists right after it.
fn inside(dump: &TreeDump, index: usize) -> impl Iterator<Item = &TreeNode> {
    dump.nodes
        .iter()
        .skip(index + 1)
        .take_while(move |node| node.parent.is_some_and(|parent| parent >= index))
        .filter(|node| node.visible)
}

/// The item the keys are at in a node that keeps the focus itself: the marked option of the list open beside a field,
/// the selected row of a table or a tree, the picked day.
pub(super) fn current(dump: &TreeDump, index: usize) -> Option<&NodeKey> {
    let node = dump.nodes.get(index)?;
    let holder = match node.role {
        Role::List | Role::Table | Role::Tree => index,
        Role::ComboBox if node.state.expanded == Some(true) => node.parent?,
        _ if is_editable_combo(node) => node.parent?,
        _ => return None,
    };
    let is_item = |node: &&TreeNode| matches!(node.role, Role::ListItem | Role::Row | Role::Cell | Role::TreeItem);
    let marked = inside(dump, holder).filter(is_item).find(|node| node.state.current);
    marked
        .or_else(|| inside(dump, holder).filter(is_item).find(|node| node.state.selected))
        .map(|node| &node.key)
}

/// What a row without a name of its own is called: the texts in it, as a browser names one.
pub(super) fn name_from_content(dump: &TreeDump, index: usize) -> Option<String> {
    let node = dump.nodes.get(index)?;
    if !matches!(node.role, Role::ListItem | Role::Row | Role::TreeItem) {
        return None;
    }
    let texts: Vec<&str> = inside(dump, index).filter_map(|node| node.text.as_deref()).collect();
    (!texts.is_empty()).then(|| texts.join(" "))
}
