//! How large a tree is by what it shows, apart from any window: what a view asks before it puts the tree somewhere.

use zelazo_ir::{Dimension, LayoutStyle, MAX_DEPTH, Node, Overflow, Role, Room, Size};

use crate::{
    convert::to_taffy,
    engine::{Flat, flatten, measure_leaf},
    measure::Measure,
    tree::Tree,
};

/// The size `root` takes in `room`, its margins included; `None` for a tree too deep to lay out.
///
/// Some boxes give way, and count along such an axis with their least size only: what scrolls on it, a box as large as a
/// part of its place (`Dimension::Percent`) with a least size in pixels, and the width of a text area. In
/// [`Room::Unlimited`] they are as large as their content.
pub fn content_size(root: &Node, room: Room, measure: &dyn Measure) -> Option<Size<f32>> {
    let flat = flatten(root, 0, |_| false, |_| ());
    if flat.iter().any(|entry| entry.depth > MAX_DEPTH) {
        return None;
    }
    Some(match room {
        Room::Unlimited => solve(&flat, None, Yields::Nowhere, measure),
        Room::Width(width) => solve(&flat, Some(width), Yields::Down, measure),
        Room::Narrowest => {
            let width = solve(&flat, Some(0.0), Yields::Across, measure).width;
            let height = solve(&flat, Some(width), Yields::Down, measure).height;
            Size { width, height }
        }
    })
}

/// Along which axis the boxes that give way count with their least size.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Yields {
    Nowhere,
    Across,
    Down,
}

fn solve(flat: &[Flat<'_>], width: Option<f32>, yields: Yields, measure: &dyn Measure) -> Size<f32> {
    let mut tree = Tree::with_capacity(flat.len());
    let mut ids = Vec::with_capacity(flat.len());
    for (index, entry) in flat.iter().enumerate() {
        let leaf = entry.node.kind.is_leaf_only();
        let id = tree.add(
            to_taffy(&counted(entry.node, yields), None, entry.runs_from_right()),
            leaf,
            index,
        );
        let parent = entry.parent.and_then(|parent| flat.get(parent).zip(ids.get(parent)));
        if let Some((_, &parent)) = parent.filter(|(above, _)| !above.node.kind.is_leaf_only()) {
            tree.append_child(parent, id);
        }
        ids.push(id);
    }
    let (Some(&root), Some(entry)) = (ids.first(), flat.first()) else {
        return Size::default();
    };
    let margin = if entry.node.layout.is_finite() {
        entry.node.layout.margin
    } else {
        LayoutStyle::default().margin
    };
    let across = margin.left + margin.right;
    let room = match yields {
        Yields::Across => Room::Narrowest,
        Yields::Nowhere => Room::Unlimited,
        Yields::Down => Room::Width((width.unwrap_or(0.0) - across).max(0.0)),
    };
    let size = tree.content_size(root, room, |index, asked| measure_leaf(flat, index, measure, asked));
    Size {
        width: size.width + across,
        height: size.height + margin.top + margin.bottom,
    }
}

fn counted(node: &Node, yields: Yields) -> LayoutStyle {
    let style = &node.layout;
    if !style.is_finite() {
        return LayoutStyle::default();
    }
    let mut counted = style.clone();
    let (size, least, overflow) = match yields {
        Yields::Nowhere => return counted,
        Yields::Across => (&mut counted.size.width, style.min_size.width, style.overflow_x),
        Yields::Down => (&mut counted.size.height, style.min_size.height, style.overflow_y),
    };
    let gives_way = match *size {
        Dimension::Px(_) => false,
        Dimension::Percent(_) if matches!(least, Dimension::Px(_)) => true,
        // Typing a long word must not push away what stands beside the field.
        _ if yields == Yields::Across && node.role == Role::TextArea => true,
        _ => matches!(overflow, Overflow::Scroll | Overflow::ScrollHidden),
    };
    if gives_way {
        *size = Dimension::Px(0.0);
    }
    counted
}
