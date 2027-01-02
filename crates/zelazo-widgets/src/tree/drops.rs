//! Rows of a tree carried to other places of the window, and things let go on them.

use std::sync::Arc;

use zelazo_app::Element;
use zelazo_ir::{NodeKey, tokens::color};

use super::{Spots, TreeView};
use crate::{
    row_drop::{RowCarry, Takers, Together, carrying, taker_under, taking},
    tree_state::{TreeInput, TreeOutcome, TreeRow, TreeState, row_of},
};

/// What of a tree takes the thing carried now, and which part of it the pointer is over.
#[derive(Clone, Default)]
pub(super) struct Drops {
    pub takers: Option<Takers>,
    /// `Some(None)` for the tree as a whole.
    pub under: Option<Option<usize>>,
}

impl<'a> TreeView<'a> {
    /// A drag from a row carries the selected ones over the window under the key of the tree, as
    /// [`crate::Table::carries_rows`] does; `TreeState::carried` says which.
    #[must_use]
    pub fn carries_rows(mut self) -> Self {
        self.carries_rows = true;
        self
    }

    /// What is carried over the window can be let go on the rows `takes` says yes to, and with `None` on the tree as a
    /// whole, as with [`crate::Table::takes_on_rows`]; a drop is told with [`crate::TreeOutcome::Dropped`]. A branch does not know
    /// that it must not go into itself: that is for `takes` to say.
    #[must_use]
    pub fn takes_on_rows(mut self, takes: impl Fn(Option<usize>, &NodeKey) -> bool + 'a) -> Self {
        self.takes = Some(Box::new(takes));
        self
    }
}

impl TreeView<'_> {
    pub(super) fn is_selected(&self, index: usize) -> bool {
        match (self.chosen, self.rows.get(index)) {
            (Some(chosen), Some(row)) => chosen.contains(&row.id),
            _ => self.selected == Some(index),
        }
    }

    pub(super) fn carried_together(&self, in_sight: &[usize]) -> Together {
        let Some(chosen) = self.chosen.filter(|_| self.carries_rows) else {
            return Together::default();
        };
        let rows = in_sight.iter().copied().filter(|&row| self.is_selected(row));
        Together {
            rows: rows.collect(),
            several: chosen.len() > 1,
        }
    }

    pub(super) fn drops(&self, spots: &Spots, in_sight: &[usize]) -> Drops {
        let Some(takes) = self.takes.as_ref().filter(|_| !self.disabled) else {
            return Drops::default();
        };
        let takers = Takers::new(self.cx, &self.key, takes, in_sight, |row| self.is_selected(row));
        let under = taker_under(self.cx, &self.key, takers.as_ref(), |y| spots.row_at(y));
        Drops { takers, under }
    }

    pub(super) fn with_drops<Msg: 'static>(
        &self,
        tree: Element<Msg>,
        drops: Drops,
        spots: &Spots,
        on_input: &Arc<dyn Fn(TreeInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let on_input = Arc::clone(on_input);
        let told: Arc<dyn Fn(RowCarry) -> Msg + Send + Sync> = Arc::new(move |step| on_input(TreeInput::Carry(step)));
        let tree = if self.carries_rows && !self.disabled {
            carrying(tree, &told)
        } else {
            tree
        };
        let Some(takers) = drops.takers else {
            return tree;
        };
        let spots = spots.clone();
        let tree = taking(tree, takers, move |y| spots.row_at(y), told);
        if drops.under == Some(None) {
            tree.style_with(|mut style| {
                style.border = Some(color::ACCENT.into());
                style
            })
        } else {
            tree
        }
    }
}

impl TreeState {
    /// The ids of the rows a drag from the tree carries ([`crate::TreeView::carries_rows`]): the selected ones, or the one
    /// pressed where it is not selected; none after a press on a mark. A branch is carried with what is in it.
    pub fn carried(&self) -> Vec<&str> {
        match self.grab.row() {
            Some(id) if !self.chosen.contains(id) => vec![id],
            Some(_) => self.chosen.iter().map(String::as_str).collect(),
            None => Vec::new(),
        }
    }

    pub(crate) fn carry(&mut self, step: RowCarry, rows: &[TreeRow]) -> TreeOutcome {
        match step {
            RowCarry::Hold(row, at_release) => {
                let id = rows.get(row).map(|row| row.id.clone());
                self.grab.hold(id, at_release);
            }
            RowCarry::LetGo => {
                if let Some((id, at_release)) = self.grab.let_go()
                    && let Some(row) = row_of(rows, &id)
                {
                    self.choose(at_release.step(row), rows);
                }
            }
            RowCarry::Away => self.grab.away(),
            RowCarry::Over(_) => {}
            RowCarry::Dropped(drop) => return TreeOutcome::Dropped(drop),
        }
        TreeOutcome::Changed
    }
}
