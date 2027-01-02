//! A table whose rows are a tree: the marks that open and close a row, and how deep it is.

use std::collections::BTreeSet;

use zelazo_app::Element;
use zelazo_behavior::visible_rows;
use zelazo_ir::Justify;

use super::{OVERSCAN, Table, columns::Place};
use crate::{
    direction::sides,
    held_parents::{HeldParent, HeldParents},
    tree_mark::{Marks, mark},
    tree_state::{TreeRow, TreeState, branches},
};

#[derive(Clone, Copy)]
pub(super) struct Levels<'a> {
    pub rows: &'a [TreeRow],
    /// The selected rows by id, when there can be any number of them.
    pub chosen: Option<&'a BTreeSet<String>>,
}

/// The rows of a table that can be opened, for its pointer handler.
pub(super) struct Openers {
    marks: Marks,
    first: usize,
    /// How deep each row in sight is, `None` for a leaf.
    depths: Vec<Option<usize>>,
}

impl Openers {
    /// Whether `x`, from the edge the text runs from, is on the mark that opens or closes the row.
    pub(super) fn hit(&self, row: usize, x: f64) -> bool {
        let at = row.checked_sub(self.first);
        let depth = at.and_then(|at| self.depths.get(at).copied()).flatten();
        depth.is_some_and(|depth| self.marks.hit(depth, x as f32))
    }

    pub(super) fn hit_held(&self, parent: &HeldParent, x: f64) -> bool {
        self.marks.hit(parent.depth, x as f32)
    }
}

impl<'a> Table<'a> {
    /// The rows are a tree, as the folders of a file manager with their sizes: `rows` (see [`crate::flatten_tree`]) take
    /// the place of the count given to [`crate::table`], and the first column shown has the indent and the mark that
    /// opens and closes a row ([`crate::TableInput::Toggle`]). Right opens a row or goes to its first child, Left closes
    /// it or goes to its parent, and a closed row over which something dragged stays opens. The selection, kept by id,
    /// comes from `state` and is scrolled into view; [`crate::TreeTableState`] keeps it together with the columns.
    #[must_use]
    pub fn tree(mut self, rows: &'a [TreeRow], state: &TreeState) -> Self {
        self.count = rows.len();
        self.selected = state.selected_row(rows);
        self.reveal = Some(state.reveal);
        self.tree = Some(Levels { rows, chosen: None });
        self
    }

    /// Like [`Self::tree`], and any number of rows can be selected (`TreeState::chosen`) as with
    /// [`Self::selects_many`], but for the rubber band.
    #[must_use]
    pub fn tree_of_many(self, rows: &'a [TreeRow], state: &'a TreeState) -> Self {
        let mut table = self.tree(rows, state);
        table.tree = Some(Levels {
            rows,
            chosen: Some(&state.chosen),
        });
        table
    }

    /// With [`Self::tree`]: the open parents of the rows at the top stay there, as in
    /// [`crate::TreeView::sticky_parents`]; a press on the mark of one arrives as [`crate::TableInput::CloseHeld`].
    #[must_use]
    pub fn sticky_parents(mut self, sticky: bool) -> Self {
        self.sticky_parents = sticky;
        self
    }

    /// The rows of a tree whose parents stay at the top.
    pub(super) fn sticky_levels(&self) -> Option<&'a [TreeRow]> {
        self.tree.filter(|_| self.sticky_parents).map(|tree| tree.rows)
    }

    pub(super) fn held_parents(&self, scroll_y: f64) -> HeldParents {
        self.sticky_levels().map_or_else(HeldParents::default, |rows| {
            HeldParents::new(rows, self.rows_in_view(), scroll_y)
        })
    }

    pub(super) fn selects_any_number(&self) -> bool {
        self.chosen.is_some() || self.tree.is_some_and(|tree| tree.chosen.is_some())
    }

    fn marks(&self, column_width: f32) -> Marks {
        Marks::new(self.cx, self.cx.controls().tree_indent, Some(column_width))
    }

    /// The cell with the mark of its row, when it is in the column that has them.
    pub(super) fn with_mark<Msg: 'static>(&self, cell: Element<Msg>, place: &Place<'_>, index: usize) -> Element<Msg> {
        let row = self.tree.and_then(|tree| tree.rows.get(index));
        let Some(row) = row.filter(|_| place.first) else {
            return cell;
        };
        let start = self.marks(place.width).at(row.depth);
        let cell = cell.map_node(|mut node| {
            let padding = &mut node.layout.padding;
            let (left, right) = sides(self.cx, start, sides(self.cx, padding.left, padding.right).1);
            (padding.left, padding.right) = (left, right);
            // The indent says how deep the row is, so it counts from the start even in a column of numbers.
            node.layout.justify = Justify::Start;
            node
        });
        let row_key = format!("{}-row-{index}", self.key);
        cell.child(mark(self.cx, &row_key, row))
    }

    pub(super) fn openers(&self, scroll_y: f64) -> Option<Openers> {
        let tree = self.tree.filter(|_| !self.whole_rows)?;
        let viewport = f64::from(self.rows_viewport());
        let built = visible_rows(self.count, f64::from(self.rows.row), viewport, scroll_y, OVERSCAN);
        Some(Openers {
            marks: self.marks(self.shown().first()?.width),
            first: built.start,
            depths: branches(tree.rows, built),
        })
    }
}
