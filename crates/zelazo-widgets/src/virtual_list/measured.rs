//! Lists whose rows are as high as their content (`VirtualList::measure_rows`).

use std::{cell::RefCell, collections::BTreeMap, fmt::Display, sync::Arc};

use zelazo_app::{Element, HeldRows};
use zelazo_behavior::max_offset;
use zelazo_ir::{BORDER_WIDTH, Room};

use super::VirtualList;
use crate::row_heights::RowHeights;

/// How often the rows in sight are looked up again after some of them turned out to have another height than guessed.
/// Rows higher than the guess leave fewer in sight and settle at once; lower ones let more in.
const MAX_ROUNDS: usize = 16;
/// After so many the guess is far off, a few rows let in at a time would not fill the list, and twice as many more are
/// measured each time.
const NEAR_ROUNDS: usize = 4;

/// Heights nearer to each other than this many pixels are the same one, summed up differently.
const SAME_HEIGHT: f64 = 0.01;

type Rows<Msg> = BTreeMap<usize, Element<Msg>>;

impl VirtualList<'_> {
    /// Finds where the rows are and which of them are in sight, and answers how to make one: a measured row is there
    /// already. `id` names the rows of a list built by `build_keyed`.
    pub(super) fn settle_rows<Msg, Id, Name, Row>(
        &mut self,
        id: Option<Name>,
        row: Row,
    ) -> impl Fn(usize) -> Element<Msg> + use<Msg, Id, Name, Row>
    where
        Msg: 'static,
        Id: Display,
        Name: Fn(usize) -> Id,
        Row: Fn(usize) -> Element<Msg>,
    {
        let mut made = Rows::new();
        match (self.measures, id) {
            (true, Some(id)) => made = self.measure_in_sight(&id, &row),
            (true, None) => made = self.measure_in_sight(&|row| row, &row),
            (false, Some(id)) if self.holds_rows => self.hold_rows(&id, None),
            (false, _) => self.keep_first_row(),
        }
        let made = RefCell::new(made);
        move |index| {
            let known = made.borrow_mut().remove(&index);
            known.unwrap_or_else(|| row(index))
        }
    }

    fn measure_in_sight<Msg: 'static, Id: Display>(
        &mut self,
        id: &impl Fn(usize) -> Id,
        row: &impl Fn(usize) -> Element<Msg>,
    ) -> Rows<Msg> {
        let mut made = Rows::new();
        let held = self.cx.held_rows(&self.key).cloned().unwrap_or_default();
        let width = (self.cx.wrap_width(&self.key)).map(|width| (width - 2.0 * BORDER_WIDTH).max(0.0));
        self.glides = held.measure() == width;
        let mut tops = held.tops_of(self.count, self.row_height, id);
        // The offset of a list that goes on with its end is left unread, or every new row would build the view again.
        let offset = (!self.is_sent()).then(|| self.cx.scroll(&self.key).y);
        let viewport = f64::from(self.height.inner(&self.cx, &self.key));
        for round in 0..MAX_ROUNDS {
            self.heights = Some(RowHeights::from_tops(Arc::clone(&tops)));
            if let Some(offset) = offset {
                let moved = held.shift(offset, self.count, id, |row| self.row_top(row));
                let to = (offset + moved).clamp(0.0, max_offset(self.total(), viewport));
                self.goes_to = (moved != 0.0).then_some(to);
            } else if let Some((request, row)) = self.reveal_row
                && self.goes_to.is_some()
            {
                let to = self.offset_showing_anew(row);
                self.goes_to = Some(to);
                self.reveal = Some((request, to));
            }
            let Some(width) = width else {
                break; // the first layout tells how wide the rows are
            };
            let mut heights = BTreeMap::new();
            let header = self.pinned().map(|pinned| pinned.row);
            for index in self.rows_with(self.overscan + rows_further(round)).chain(header) {
                if made.contains_key(&index) {
                    continue;
                }
                let element = row(index);
                if let Some(size) = self.cx.measure(&element, Room::Width(width)) {
                    heights.insert(index, f64::from(size.height.ceil()));
                }
                made.insert(index, element);
            }
            let Some(changed) = with_heights(&tops, &heights) else {
                break;
            };
            tops = changed;
        }
        let by = match (offset, self.goes_to) {
            (Some(offset), Some(to)) => to - offset,
            _ => 0.0,
        };
        let rows = HeldRows::new(self.count, self.visible(), id, |row| self.row_top(row)).with_tops(tops);
        let rows = match width {
            Some(width) => rows.measured_by(width),
            None => rows,
        };
        self.cx.hold_rows(&self.key, rows, by);
        made
    }

    /// Where a list that was asked to show a row goes, counted from where it is and not from where the last round sent it.
    fn offset_showing_anew(&mut self, row: usize) -> f64 {
        self.goes_to = None;
        self.offset_showing(row)
    }
}

fn rows_further(round: usize) -> usize {
    round.checked_sub(NEAR_ROUNDS).map_or(0, |far| 1 << far)
}

/// The tops after the rows in `heights` got those heights; `None` when they had them.
fn with_heights(tops: &Arc<[f64]>, heights: &BTreeMap<usize, f64>) -> Option<Arc<[f64]>> {
    let differs = |(row, height): (&usize, &f64)| {
        let is = tops.get(row + 1).zip(tops.get(*row)).map(|(end, top)| end - top);
        is.is_some_and(|is| (is - height).abs() > SAME_HEIGHT)
    };
    let first = *heights.iter().find(|entry| differs(*entry))?.0;
    let mut changed: Vec<f64> = tops.to_vec();
    let mut moved = 0.0;
    for row in first..tops.len().saturating_sub(1) {
        let (Some(top), Some(end)) = (tops.get(row), tops.get(row + 1)) else {
            break;
        };
        if let Some(height) = heights.get(&row) {
            moved += height - (end - top);
        }
        if let Some(slot) = changed.get_mut(row + 1) {
            *slot = end + moved;
        }
    }
    Some(changed.into())
}
