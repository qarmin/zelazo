//! Which nodes are hidden by others painted over them, asked for every node of a layout.

use crate::{Layout, NodeLayout, Rect};

/// Nodes painted one after another mostly lie side by side, so many are passed over by the box around them all.
const TOGETHER: usize = 64;

/// The opaque nodes of a layout ([`Layout::covers`]).
#[derive(Debug)]
pub struct Covers<'a> {
    /// The first node after the subtree of each node: the nodes are listed in tree order.
    ends: Vec<usize>,
    /// The topmost node first, with what shows of it.
    opaque: Vec<(&'a NodeLayout, Rect)>,
    /// The left, top, right and bottom edge of the box around every `TOGETHER` of them.
    around: Vec<[f32; 4]>,
}

impl Layout {
    pub fn covers(&self) -> Covers<'_> {
        let nodes = self.nodes();
        let mut ends: Vec<usize> = (1..=nodes.len()).collect();
        for (index, node) in nodes.iter().enumerate().rev() {
            let end = ends.get(index).copied().unwrap_or_default();
            if let Some(around) = node.parent.and_then(|parent| ends.get_mut(parent)) {
                *around = end.max(*around);
            }
        }
        let topmost_first = self
            .paint_order_indices()
            .iter()
            .rev()
            .filter_map(|&index| nodes.get(index));
        let opaque: Vec<_> = topmost_first
            .filter(|node| node.opaque)
            .filter_map(|node| Some((node, node.visible_rect()?)))
            .collect();
        let around = opaque.chunks(TOGETHER).map(around).collect();
        Covers { ends, opaque, around }
    }
}

fn edges(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.right(), rect.bottom()]
}

fn around(nodes: &[(&NodeLayout, Rect)]) -> [f32; 4] {
    let none = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    nodes
        .iter()
        .map(|(_, rect)| edges(*rect))
        .fold(none, |[left, top, right, bottom], edges| {
            let [x, y, end, under] = edges;
            [left.min(x), top.min(y), right.max(end), bottom.max(under)]
        })
}

/// Whether boxes with these edges may lie over each other.
fn may_meet([left, top, right, bottom]: [f32; 4], [x, y, end, under]: [f32; 4]) -> bool {
    left <= end && x <= right && top <= under && y <= bottom
}

impl<'a> Covers<'a> {
    /// The topmost node painted over `node` that is neither its ancestor nor its descendant and hides part of it.
    pub fn over(&self, node: &NodeLayout) -> Option<&'a NodeLayout> {
        let visible = node.visible_rect()?;
        let blocks = self.opaque.chunks(TOGETHER).zip(&self.around);
        blocks
            .take_while(|(nodes, _)| nodes.first().is_some_and(|(top, _)| top.z > node.z))
            .filter(|(_, around)| may_meet(**around, edges(visible)))
            .flat_map(|(nodes, _)| nodes)
            .take_while(|(other, _)| other.z > node.z)
            .find(|(other, rect)| rect.intersect(visible).is_some() && !self.related(node.index, other.index))
            .map(|(other, _)| *other)
    }

    fn related(&self, a: usize, b: usize) -> bool {
        self.holds(a, b) || self.holds(b, a)
    }

    fn holds(&self, ancestor: usize, of: usize) -> bool {
        ancestor < of && self.ends.get(ancestor).is_some_and(|end| of < *end)
    }
}
