use std::ops::Range;

/// One step of a selection of many rows, whatever asked for it: a press, a key or a command of the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectStep {
    /// This row and no other.
    Only(usize),
    /// This row changes sides, the others stay.
    Toggle(usize),
    /// The rows from the anchor to this one and no others.
    Extend(usize),
    /// The rows from the anchor to this one take the side the anchor is on, the others stay.
    ExtendKeeping(usize),
    /// The cursor goes to this row and nothing is selected.
    Cursor(usize),
    /// All of `count` rows.
    All {
        count: usize,
    },
    Nothing,
}

/// Which rows of a list are selected, any number of them. They are kept as ranges, so a million selected rows cost as
/// much as one. The cursor is the row the keys go on from; the anchor is where a range grown with Shift starts, the
/// row pressed or reached last without it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MultiSelection {
    /// In order, apart from each other, none empty.
    ranges: Vec<Range<usize>>,
    anchor: Option<usize>,
    cursor: Option<usize>,
}

impl MultiSelection {
    pub fn contains(&self, row: usize) -> bool {
        let after = self.ranges.partition_point(|range| range.end <= row);
        self.ranges.get(after).is_some_and(|range| range.contains(&row))
    }

    /// The selected rows as ranges in order that do not touch each other.
    pub fn ranges(&self) -> &[Range<usize>] {
        &self.ranges
    }

    /// The selected rows in order.
    pub fn rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.ranges.iter().cloned().flatten()
    }

    /// How many rows are selected.
    pub fn len(&self) -> usize {
        self.ranges.iter().map(ExactSizeIterator::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn apply(&mut self, step: SelectStep) {
        match step {
            SelectStep::Only(row) => {
                self.ranges.clear();
                self.add(only(row));
                self.start_at(row);
            }
            SelectStep::Toggle(row) => {
                if self.contains(row) {
                    self.remove(only(row));
                } else {
                    self.add(only(row));
                }
                self.start_at(row);
            }
            SelectStep::Extend(row) => match self.anchor {
                Some(anchor) => {
                    self.ranges.clear();
                    self.add(between(anchor, row));
                    self.cursor = Some(row);
                }
                None => self.apply(SelectStep::Only(row)),
            },
            SelectStep::ExtendKeeping(row) => match self.anchor {
                Some(anchor) => {
                    if self.contains(anchor) {
                        self.add(between(anchor, row));
                    } else {
                        self.remove(between(anchor, row));
                    }
                    self.cursor = Some(row);
                }
                None => self.apply(SelectStep::Toggle(row)),
            },
            SelectStep::Cursor(row) => self.cursor = Some(row),
            SelectStep::All { count } => {
                self.ranges.clear();
                self.add(0..count);
            }
            SelectStep::Nothing => self.ranges.clear(),
        }
    }

    fn start_at(&mut self, row: usize) {
        self.anchor = Some(row);
        self.cursor = Some(row);
    }

    /// Selects these rows too, without moving the cursor: what a rubber band covers.
    pub fn add(&mut self, rows: Range<usize>) {
        if rows.is_empty() {
            return;
        }
        let first = self.ranges.partition_point(|range| range.end < rows.start);
        let end = self.ranges.partition_point(|range| range.start <= rows.end);
        let touched = self.ranges.get(first..end).unwrap_or_default();
        let joined = touched.first().map_or(rows.start, |range| range.start.min(rows.start))
            ..touched.last().map_or(rows.end, |range| range.end.max(rows.end));
        self.ranges.splice(first..end, [joined]);
    }

    pub fn remove(&mut self, rows: Range<usize>) {
        if rows.is_empty() {
            return;
        }
        let first = self.ranges.partition_point(|range| range.end <= rows.start);
        let end = self.ranges.partition_point(|range| range.start < rows.end);
        let touched = self.ranges.get(first..end).unwrap_or_default();
        let before = touched.first().map(|range| range.start..rows.start);
        let after = touched.last().map(|range| rows.end..range.end);
        let left: Vec<Range<usize>> = before
            .into_iter()
            .chain(after)
            .filter(|part| !part.is_empty())
            .collect();
        self.ranges.splice(first..end, left);
    }

    /// The list has `count` rows now: rows past its end are gone and the cursor goes to the last one.
    pub fn set_count(&mut self, count: usize) {
        self.remove(count..usize::MAX);
        self.anchor = self.anchor.filter(|&row| row < count);
        self.cursor = self
            .cursor
            .and_then(|row| count.checked_sub(1).map(|last| row.min(last)));
    }

    /// The rows stand elsewhere now, as after a sort or a filter: `place` tells where, `None` for one that is gone.
    pub fn moved(&mut self, place: impl Fn(usize) -> Option<usize>) {
        let mut rows: Vec<usize> = self.rows().filter_map(&place).collect();
        rows.sort_unstable();
        self.ranges.clear();
        for row in rows {
            match self.ranges.last_mut() {
                Some(last) if last.end >= row => last.end = row + 1,
                _ => self.ranges.push(only(row)),
            }
        }
        self.anchor = self.anchor.and_then(&place);
        self.cursor = self.cursor.and_then(&place);
    }
}

fn only(row: usize) -> Range<usize> {
    row..row.saturating_add(1)
}

fn between(a: usize, b: usize) -> Range<usize> {
    a.min(b)..a.max(b).saturating_add(1)
}

#[cfg(test)]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "a selection of one range is a slice of one range"
)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn after(steps: &[SelectStep]) -> MultiSelection {
        let mut selection = MultiSelection::default();
        for step in steps {
            selection.apply(*step);
        }
        selection
    }

    #[test]
    fn a_range_grows_and_shrinks_from_where_it_was_started() {
        use SelectStep::{Extend, Only};
        assert_eq!(after(&[Only(5), Extend(8)]).ranges(), [5..9]);
        assert_eq!(after(&[Only(5), Extend(8), Extend(6)]).ranges(), [5..7]);
        let turned = after(&[Only(5), Extend(8), Extend(2)]);
        assert_eq!((turned.ranges(), turned.cursor()), ([2..6].as_slice(), Some(2)));
        assert_eq!(after(&[Extend(4)]).ranges(), [4..5], "nothing to start from");
    }

    #[test]
    fn a_kept_selection_gets_the_side_of_the_row_a_range_starts_at() {
        use SelectStep::{Cursor, ExtendKeeping, Only, Toggle};
        let added = after(&[Only(1), Toggle(5), ExtendKeeping(7)]);
        assert_eq!(added.ranges(), [1..2, 5..8]);
        let mut taken = added;
        taken.apply(Toggle(6));
        assert_eq!(taken.ranges(), [1..2, 5..6, 7..8]);
        taken.apply(ExtendKeeping(9));
        assert_eq!(taken.ranges(), [1..2, 5..6]);
        taken.apply(Cursor(3));
        assert_eq!((taken.len(), taken.cursor()), (2, Some(3)));
        taken.apply(Toggle(3));
        assert_eq!(taken.rows().collect::<Vec<_>>(), [1, 3, 5]);
    }

    #[test]
    fn everything_is_one_range_and_an_empty_list_has_nothing() {
        let mut all = after(&[
            SelectStep::Only(3),
            SelectStep::All { count: 1_000_000 },
            SelectStep::Toggle(10),
        ]);
        assert_eq!(all.ranges(), [0..10, 11..1_000_000]);
        assert_eq!(all.len(), 999_999);
        all.set_count(11);
        assert_eq!((all.ranges(), all.cursor()), ([0..10].as_slice(), Some(10)));
        all.set_count(0);
        assert_eq!(all, MultiSelection::default());
        assert!(after(&[SelectStep::All { count: 0 }]).is_empty());
        assert!(after(&[SelectStep::Only(1), SelectStep::Nothing]).is_empty());
    }

    #[test]
    fn rows_stay_selected_where_a_sort_puts_them() {
        let mut selection = after(&[SelectStep::Only(0), SelectStep::Toggle(2), SelectStep::Toggle(3)]);
        selection.moved(|row| (row != 2).then_some(3 - row));
        assert_eq!(selection.rows().collect::<Vec<_>>(), [0, 3]);
        assert_eq!(selection.cursor(), Some(0));
    }

    #[test]
    fn ranges_are_the_set_of_rows_they_stand_for() {
        const ROWS: usize = 24;
        let mut selection = MultiSelection::default();
        let mut set = BTreeSet::new();
        let mut seed = 7_usize;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            (seed >> 8) % below
        };
        for _ in 0..5000 {
            let (start, length) = (next(ROWS), next(6));
            let rows = start..start + length;
            if next(2) == 0 {
                selection.add(rows.clone());
                set.extend(rows);
            } else {
                selection.remove(rows.clone());
                set.retain(|row| !rows.contains(row));
            }
            assert!(selection.rows().eq(set.iter().copied()), "{selection:?} is not {set:?}");
            assert!(selection.ranges().iter().all(|range| !range.is_empty()));
            assert!(selection.ranges().is_sorted_by(|a, b| a.end < b.start), "{selection:?}");
            assert!((0..ROWS + 6).all(|row| selection.contains(row) == set.contains(&row)));
        }
    }
}
