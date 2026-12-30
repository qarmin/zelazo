//! The mark in front of a branch, in a tree and in a table whose rows are one.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::NodeKey;

use crate::{
    direction::onward,
    icons::{Glyph, blank, glyph},
    tree_state::TreeRow,
};

/// Width of the disclosure mark in front of a label; a press inside it expands or collapses the row.
pub(crate) const MARK: f32 = 16.0;
/// What a deep row keeps of its label beside the mark when the indent would push it out of a narrow tree.
const LABEL_ROOM: f32 = 40.0;

/// Where the marks of a tree stand.
#[derive(Clone, Copy)]
pub(crate) struct Marks {
    /// The mark of a root, from the start of the row.
    start: f32,
    indent: f32,
    farthest: f32,
}

impl Marks {
    /// `width` is the room for the marks and the labels beside them, when it is known.
    pub(crate) fn new(cx: &ViewCx, indent: f32, width: Option<f32>) -> Self {
        let start = cx.space(Space::Xs);
        let farthest = width.map_or(f32::INFINITY, |width| width - MARK - LABEL_ROOM);
        Self {
            start,
            indent,
            farthest: farthest.max(start),
        }
    }

    /// How far the mark of a row stands from its start.
    pub(crate) fn at(self, depth: usize) -> f32 {
        (self.start + depth as f32 * self.indent).min(self.farthest)
    }

    /// Whether `x`, from the start of the row, is on the mark of a row this deep.
    pub(crate) fn hit(self, depth: usize, x: f32) -> bool {
        let mark = self.at(depth);
        x >= mark && x < mark + MARK
    }
}

pub(crate) fn mark<Msg>(cx: &ViewCx, row_key: &str, row: &TreeRow) -> Element<Msg> {
    let key = NodeKey::joined(row_key, "-mark");
    match (row.has_children, row.expanded) {
        (true, true) => glyph(key.as_str(), Glyph::ChevronDown, MARK),
        (true, false) => glyph(key.as_str(), onward(cx), MARK),
        (false, _) => blank(key.as_str(), MARK),
    }
}
