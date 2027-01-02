//! Rows of a table carried to other places of the window, and things let go on them.

use std::{ops::Range, sync::Arc};

use zelazo_app::Element;
use zelazo_behavior::{SelectStep, visible_rows};
use zelazo_ir::{NodeKey, tokens::color};

use super::{OVERSCAN, Table, input::Spots};
use crate::{
    row_drop::{RowCarry, Takers, carrying, taker_under, taking},
    table_input::{TableInput, TableOutcome},
    table_state::TableState,
};

/// What of a table takes the thing carried now, and which part of it the pointer is over.
#[derive(Clone, Default)]
pub(super) struct Drops {
    takers: Option<Takers>,
    /// `Some(None)` for the table as a whole.
    pub under: Option<Option<usize>>,
}

impl<'a> Table<'a> {
    /// A drag from a row carries the selected ones over the window under the key of the table (see [`Element::carries`]),
    /// to a node with [`Element::on_drag_over`] or to rows that [take](Self::takes_on_rows) them, also of this table;
    /// `TableState::carried` and `TreeState::carried` say which rows, and a [`crate::drag_picture`] shows them. A press on
    /// one of several selected rows lets the others go when the button comes up. Held at the edge it scrolls the rows, a
    /// finger scrolls them as without it. Takes the drags of a [`Self::rubber_band`].
    #[must_use]
    pub fn carries_rows(mut self) -> Self {
        self.carries_rows = true;
        self
    }

    /// What is carried over the window ([`Element::carries`], or rows of this or another table) can be let go on the rows
    /// `takes` says yes to, as files on a folder, and with `None` on the table as a whole: beside the rows and on those
    /// that do not take it. What would take it gets a frame, and a drop is told with [`crate::TableOutcome::Dropped`]. It
    /// is asked about the rows in sight, and a selected row never takes the selection it is in.
    #[must_use]
    pub fn takes_on_rows(mut self, takes: impl Fn(Option<usize>, &NodeKey) -> bool + 'a) -> Self {
        self.takes = Some(Box::new(takes));
        self
    }
}

impl Table<'_> {
    pub(super) fn carries(&self) -> bool {
        self.carries_rows && self.cells.is_none() && !self.disabled
    }

    /// The selected rows in sight, when there are several: a press on one may begin to carry them all.
    pub(super) fn carried_together(&self, scroll_y: f64) -> Vec<usize> {
        let several = match (self.chosen, self.tree.and_then(|tree| tree.chosen)) {
            (Some(chosen), _) => chosen.len() > 1,
            (None, Some(chosen)) => chosen.len() > 1,
            (None, None) => false,
        };
        if !several || !self.carries() {
            return Vec::new();
        }
        let mut rows = self.in_sight(scroll_y);
        rows.retain(|&row| self.is_selected(row));
        rows
    }

    /// Something that could be let go here is carried: the row under it has the look of a taker or none.
    pub(super) fn takes_something(&self) -> bool {
        self.drops.takers.is_some()
    }

    fn in_sight(&self, scroll_y: f64) -> Vec<usize> {
        let viewport = f64::from(self.rows_viewport());
        let built = visible_rows(self.count, f64::from(self.rows.row), viewport, scroll_y, OVERSCAN);
        built.chain(self.held.painted().map(|parent| parent.row)).collect()
    }

    pub(super) fn drops(&self, spots: &Spots) -> Drops {
        let Some(takes) = self.takes.as_ref().filter(|_| !self.disabled) else {
            return Drops::default();
        };
        let rows = self.in_sight(spots.scroll_y());
        let takers = Takers::new(self.cx, &self.key, takes, &rows, |row| self.is_selected(row));
        let under = taker_under(self.cx, &self.key, takers.as_ref(), |y| spots.row_at(y));
        Drops { takers, under }
    }

    pub(super) fn with_drops<Msg: 'static>(
        &self,
        table: Element<Msg>,
        spots: &Arc<Spots>,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let on_input = Arc::clone(on_input);
        let told: Arc<dyn Fn(RowCarry) -> Msg + Send + Sync> = Arc::new(move |step| on_input(TableInput::Carry(step)));
        let table = if self.carries() { carrying(table, &told) } else { table };
        let Some(takers) = self.drops.takers.clone() else {
            return table;
        };
        let spots = Arc::clone(spots);
        let table = taking(table, takers, move |y| spots.row_at(y), told);
        if self.drops.under == Some(None) {
            table.style_with(|mut style| {
                style.border = Some(color::ACCENT.into());
                style
            })
        } else {
            table
        }
    }
}

impl TableState {
    /// The rows a drag from the table carries ([`crate::Table::carries_rows`]), in order: the selected ones, or the one
    /// pressed where it is not selected; none after a press on the mark of a tree.
    pub fn carried(&self) -> Vec<Range<usize>> {
        match self.grab.row() {
            Some(&row) if !self.chosen.contains(row) => vec![Range {
                start: row,
                end: row + 1,
            }],
            Some(_) => self.chosen.ranges().to_vec(),
            None => Vec::new(),
        }
    }

    pub(crate) fn carry(&mut self, step: RowCarry) -> TableOutcome {
        match step {
            RowCarry::Hold(row) => self.grab.hold(Some(row)),
            RowCarry::LetGo => {
                if let Some(row) = self.grab.let_go() {
                    self.choose(SelectStep::Only(row));
                }
            }
            RowCarry::Away => self.grab.away(),
            RowCarry::Over(_) => {}
            RowCarry::Dropped(drop) => return TableOutcome::Dropped(drop),
        }
        TableOutcome::Changed
    }
}
