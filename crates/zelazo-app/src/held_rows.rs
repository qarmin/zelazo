//! Lists that keep the rows in view where they are while others come, go or change their height above them
//! (`VirtualList::keep_rows_in_view`): a log that grows at its top, a feed.

use std::{
    collections::BTreeMap,
    fmt::{Display, Write},
    sync::{Arc, PoisonError, atomic::Ordering},
};

use zelazo_ir::NodeKey;

use crate::{UiStore, ViewCx};

/// How many rows further up and down a row is looked for before the list stays at its offset.
const SEARCHED_ROWS: usize = 10_000;

/// The rows a list built: which they were and where.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeldRows {
    /// All rows of the list, not only the built ones.
    count: usize,
    /// The number, the name and the top of each built row, from the first on.
    built: Vec<(usize, String, f64)>,
    /// What all rows were as high as, when they only change their heights together.
    measure: Option<f32>,
}

/// What a build says of a list: its rows, and how far it scrolled the list to hold the ones in view.
pub(crate) type Ask = (HeldRows, f64);

impl HeldRows {
    /// The rows `built` of `count`; `id` names a row and `top` says where it starts.
    pub fn new<Id: Display>(
        count: usize,
        built: std::ops::Range<usize>,
        id: impl Fn(usize) -> Id,
        top: impl Fn(usize) -> f64,
    ) -> Self {
        let built = built.map(|row| (row, id(row).to_string(), top(row))).collect();
        Self {
            count,
            built,
            measure: None,
        }
    }

    /// These rows change their heights only all together, when `measure` changes: the height of each of them, or the size
    /// of the user's text.
    #[must_use]
    pub fn measured_by(mut self, measure: f32) -> Self {
        self.measure = Some(measure);
        self
    }

    pub fn measure(&self) -> Option<f32> {
        self.measure
    }

    /// How far a list of `count` rows now, scrolled to `offset`, has to scroll so that the first row that was in view
    /// stays where it is; of a row that went the next one stays. 0 at the very start, where new rows are to be seen,
    /// and where none of the rows is found.
    pub fn shift<Id: Display>(
        &self,
        offset: f64,
        count: usize,
        id: impl Fn(usize) -> Id,
        top: impl Fn(usize) -> f64,
    ) -> f64 {
        if offset <= 0.0 {
            return 0.0;
        }
        // A row that begins above the offset is the first in view when the next one begins below it.
        let first = self
            .built
            .partition_point(|(_, _, top)| *top <= offset)
            .saturating_sub(1);
        let in_view = self.built.get(first..).unwrap_or_default();
        if in_view.first().is_none_or(|(_, _, top)| *top > offset) {
            return 0.0;
        }
        let start = in_view.first().map_or(0, |(row, _, _)| *row);
        let came_above = (start + count).checked_sub(self.count);
        let steps =
            (1..=SEARCHED_ROWS.min(count.max(start))).flat_map(|away| [start.checked_sub(away), Some(start + away)]);
        let mut found: Option<(usize, f64)> = None;
        let mut name = String::new();
        let rows = [Some(start), came_above].into_iter().chain(steps).flatten();
        for now in rows.filter(|row| *row < count) {
            name.clear();
            if write!(name, "{}", id(now)).is_err() {
                continue;
            }
            // Only a row nearer to the top of the view than the one found so far is of use.
            let nearer = found.map_or(in_view, |(place, _)| in_view.get(..place).unwrap_or_default());
            if let Some(place) = nearer.iter().position(|(_, held, _)| *held == name) {
                let old_top = nearer.get(place).map_or(0.0, |(_, _, top)| *top);
                found = Some((place, top(now) - old_top));
                if place == 0 {
                    break;
                }
            }
        }
        found
            .map(|(_, moved)| moved)
            .filter(|moved| moved.is_finite())
            .unwrap_or(0.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    rows: HeldRows,
    /// How far the list was scrolled in all to hold its rows, which nobody saw: the rows stood still.
    unseen: f64,
}

impl UiStore {
    /// Takes the rows the lists built and scrolls those that hold theirs; whether one was scrolled.
    pub(crate) fn rows_asked(&mut self, asked: BTreeMap<NodeKey, Ask>) -> bool {
        let last = std::mem::take(&mut self.held_rows);
        let mut held = BTreeMap::new();
        let mut scrolled = false;
        for (key, (rows, by)) in asked {
            let mut unseen = last.get(&key).map_or(0.0, |held| held.unseen);
            if by != 0.0 {
                unseen += by;
                let mut to = self.scroll.get(&key).copied().unwrap_or_default();
                to.y += by;
                self.settle_scroll(&key, to);
                scrolled = true;
            }
            held.insert(key, Held { rows, unseen });
        }
        self.held_rows = Arc::new(held);
        scrolled
    }

    /// How far a list was scrolled in all since it shows only so that its rows stay where they are
    /// (`VirtualList::keep_rows_in_view`): what follows the offset over time adds the difference.
    pub fn unseen_scroll(&self, key: &NodeKey) -> f64 {
        self.held_rows.get(key).map_or(0.0, |held| held.unseen)
    }
}

impl ViewCx {
    /// The rows the list with this key built last with [`ViewCx::hold_rows`].
    pub fn held_rows(&self, key: &str) -> Option<&HeldRows> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.held_rows.get(&self.key(key)).map(|held| &held.rows)
    }

    /// Says which rows the list with this key builds and scrolls it on `by` as much as they moved
    /// ([`HeldRows::shift`]), so that they stand where they stood. Ask in every build.
    pub fn hold_rows(&self, key: &str, rows: HeldRows, by: f64) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let mut asked = self.rows_asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.insert(self.key(key), (rows, by));
    }

    /// Where a list whose rows are all `row_height` high goes so that it goes on with the row it shows first, when they
    /// had another height in its last build (the user's text got larger); `None` for one that stays where it is, as it
    /// always does unless it `holds`. Where a row holds several items, `row_height` is the part of it for one of them, so
    /// a list that fits more of them in a row goes on with the same items. Ask in every build, and build for that offset.
    pub fn hold_equal_rows(&self, key: &str, row_height: f32, holds: bool) -> Option<f64> {
        let before = self.held_rows(key).and_then(HeldRows::measure);
        let to = before
            .filter(|before| holds && *before > 0.0 && before.to_bits() != row_height.to_bits())
            .and_then(|before| {
                let offset = self.scroll(key).y;
                let to = (offset / f64::from(before) * f64::from(row_height)).round();
                (to.is_finite() && offset > 0.0).then_some((offset, to))
            });
        let rows = HeldRows::default().measured_by(row_height);
        self.hold_rows(key, rows, to.map_or(0.0, |(offset, to)| to - offset));
        to.map(|(_, to)| to)
    }

    pub(crate) fn take_rows_asked(&self) -> BTreeMap<NodeKey, Ask> {
        std::mem::take(&mut *self.rows_asked.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f64 = 20.0;

    fn top(row: usize) -> f64 {
        row as f64 * ROW
    }

    /// How far the list of `now` scrolls that showed rows 2 to 5 of `before` from the middle of row 2 on.
    fn shift(before: &[u32], now: &[u32]) -> f64 {
        let held = HeldRows::new(before.len(), 1..6, |row| before[row], top);
        held.shift(50.0, now.len(), |row| now[row], top)
    }

    #[test]
    fn the_first_row_in_view_that_is_still_there_stays() {
        let before = [0, 1, 2, 3, 4, 5, 6, 7];
        for (now, by) in [
            (vec![0, 1, 2, 3, 4, 5, 6, 7, 8], 0.0),
            (vec![90, 91, 0, 1, 2, 3, 4, 5, 6, 7], 40.0),
            (vec![1, 2, 3, 4, 5, 6, 7], -20.0),
            (vec![0, 1, 3, 4, 5, 6, 7], -20.0),
            (vec![90, 91, 92, 0, 1, 2, 3], 60.0),
            (vec![90, 91, 0, 1, 2, 80, 3, 4, 5, 6, 7], 40.0),
            (vec![6, 7, 8, 9], 0.0),
            (vec![], 0.0),
        ] {
            assert_eq!(shift(&before, &now), by, "{now:?}");
        }
    }

    #[test]
    fn nothing_is_held_at_the_start_and_away_from_the_rows_known() {
        let held = HeldRows::new(100, 10..20, |row| row, top);
        let inserted = |offset| held.shift(offset, 101, |row| row.wrapping_sub(1), top);
        assert_eq!([0.0, 100.0, 210.0].map(inserted), [0.0, 0.0, 20.0]);
        assert_eq!(HeldRows::default().shift(50.0, 3, |row| row, top), 0.0);
    }

    #[test]
    fn a_row_that_grew_above_the_view_moves_the_rest() {
        let held = HeldRows::new(100, 0..10, |row| row, top);
        assert_eq!(held.shift(50.0, 100, |row| row, |row| top(row) + 7.0), 7.0);
    }
}
