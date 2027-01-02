//! The rubber band over the rows of a table.

use std::sync::Arc;

use zelazo_app::{DragMove, Element, ScrollOffset};

use super::Table;
use crate::{
    held_band::{BandStep, held},
    selection_band::Band,
    table_input::{RowBand, TableInput},
};

impl Table<'_> {
    pub(super) fn hears_band(&self) -> bool {
        self.rubber_band.is_some() && self.chosen.is_some() && !self.disabled && !self.carries_rows
    }

    pub(super) fn held_band(&self) -> Option<&Band> {
        held(self.cx, &self.key, self.rubber_band.flatten()).filter(|_| self.hears_band())
    }

    /// A step of a drag of the table, or its end, as one over the rows alone.
    pub(super) fn band_handler(
        &self,
        scroll: ScrollOffset,
    ) -> impl Fn(DragMove, bool) -> RowBand + Send + Sync + 'static {
        let (count, rows) = (self.count, self.rows);
        move |mut drag, ended| {
            drag.y -= rows.head();
            RowBand {
                step: BandStep { drag, scroll, ended },
                count,
                row_height: rows.row,
            }
        }
    }
}

pub(super) fn heard<Msg: 'static>(
    table: Element<Msg>,
    band: impl Fn(DragMove, bool) -> RowBand + Send + Sync + 'static,
    on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
) -> Element<Msg> {
    let given_up = on_input(TableInput::DropBand);
    let on_input = Arc::clone(on_input);
    let step = Arc::new(move |drag, ended| on_input(TableInput::Band(band(drag, ended))));
    let end = Arc::clone(&step);
    table
        .on_drag(move |drag| step(drag, false))
        .on_drop(move |drop| end(drop, true))
        .on_drag_cancel(given_up)
        .drag_scrolls_at_edges()
        .drag_yields_to_scroll()
}
