//! Lists whose rows in view stay where they are while the content around them changes.

use std::fmt::Display;

use zelazo_app::HeldRows;

use super::VirtualList;

impl VirtualList<'_> {
    /// Whether the list goes somewhere anyway, to where it was asked to or on with its end.
    pub(super) fn is_sent(&self) -> bool {
        self.goes_to.is_some()
            || self
                .keep_at_end
                .is_some_and(|request| self.cx.keep_at_end_on_request(&self.key, request))
    }

    /// Shows the same row first after all of them got another height, as with the user's larger text, or hold another
    /// number of items.
    pub(crate) fn keep_first_row(&mut self) {
        if self.heights.is_some() {
            let measure = self.cx.theme().text_scale.get();
            self.hold_rows(&|row| row, Some(measure));
            return;
        }
        let per_row = match self.items {
            Some(_) if self.cx.viewport(&self.key).is_none() => return, // how many fit is only a guess yet
            Some((per_row, _)) => per_row.max(1) as f32,
            None => 1.0,
        };
        if let Some(to) = (self.cx).hold_equal_rows(&self.key, self.row_height / per_row, !self.is_sent()) {
            self.goes_to = Some(to);
        }
    }

    /// Scrolls on by how much the rows in view moved since the last build, with a `measure` only when that changed, unless
    /// the list goes somewhere anyway.
    pub(super) fn hold_rows<Id: Display>(&mut self, id: &impl Fn(usize) -> Id, measure: Option<f32>) {
        let follows = self.is_sent();
        // The offset of a list that goes on with its end is left unread, or every new row would build the view again.
        if follows && measure.is_some() {
            return;
        }
        let offset = self.cx.scroll(&self.key).y;
        let changed = |held: &HeldRows| measure.is_none() || held.measure() != measure;
        let moved = match self.cx.held_rows(&self.key) {
            Some(held) if !follows && changed(held) => held.shift(offset, self.count, id, |row| self.row_top(row)),
            _ => 0.0,
        };
        let viewport = f64::from(self.height.inner(&self.cx, &self.key));
        let to = (offset + moved).clamp(0.0, (self.total() - viewport).max(0.0));
        let by = if moved == 0.0 { 0.0 } else { to - offset };
        if by != 0.0 {
            self.goes_to = Some(to);
        }
        let rows = HeldRows::new(self.count, self.visible(), id, |row| self.row_top(row));
        let rows = match measure {
            Some(measure) => rows.measured_by(measure),
            None => rows,
        };
        self.cx.hold_rows(&self.key, rows, by);
    }
}
