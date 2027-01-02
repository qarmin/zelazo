use std::sync::Arc;

/// The rows of a list that are titles of those after them (`VirtualList::sticky_rows`): made once when the rows change
/// and kept in the state, cheap to clone and searched by halves, so a million rows cost as much per frame as twenty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickyRows(Arc<[usize]>);

/// A header away from its own place, as rows of its group are in sight and it would not be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pinned {
    pub row: usize,
    /// Where it stands in the content of the list.
    pub top: f64,
    pub height: f64,
}

impl Pinned {
    pub(crate) fn covers(&self, y: f64) -> bool {
        (self.top..self.top + self.height).contains(&y)
    }
}

impl StickyRows {
    pub fn new(rows: impl IntoIterator<Item = usize>) -> Self {
        let mut rows: Vec<usize> = rows.into_iter().collect();
        rows.sort_unstable();
        rows.dedup();
        Self(rows.into())
    }

    pub(crate) fn contains(&self, row: usize) -> bool {
        self.0.binary_search(&row).is_ok()
    }

    /// The header of the group `row` is in; `None` for a header and for a row before the first one.
    pub(crate) fn above(&self, row: usize) -> Option<usize> {
        let at = self.0.partition_point(|header| *header <= row);
        let header = *self.0.get(at.checked_sub(1)?)?;
        (header != row).then_some(header)
    }

    /// The header that stays at the top of a list scrolled to `offset`, pushed out by the next one. `top(i)` is where
    /// row `i` starts.
    pub(crate) fn pinned(&self, offset: f64, top: impl Fn(usize) -> f64) -> Option<Pinned> {
        let next = self.0.partition_point(|row| top(*row) < offset);
        let row = *self.0.get(next.checked_sub(1)?)?;
        let height = top(row + 1) - top(row);
        let pushed = (self.0.get(next)).map_or(offset, |next| offset.min(top(*next) - height));
        (pushed + height > offset && pushed > top(row)).then_some(Pinned {
            row,
            top: pushed,
            height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows of 10, headers before rows 0, 5 and 6.
    fn pinned(offset: f64) -> Option<(usize, f64)> {
        let rows = StickyRows::new([5, 0, 6]);
        let pinned = rows.pinned(offset, |row| row as f64 * 10.0);
        pinned.map(|pinned| (pinned.row, pinned.top))
    }

    #[test]
    fn a_header_stays_until_the_next_one_pushes_it_out() {
        assert_eq!(pinned(0.0), None, "it is where it belongs");
        assert_eq!(pinned(3.0), Some((0, 3.0)));
        assert_eq!(pinned(40.0), Some((0, 40.0)));
        assert_eq!(pinned(44.0), Some((0, 40.0)), "the next one pushes");
        assert_eq!(pinned(50.0), None);
        assert_eq!(pinned(55.0), None, "a group without rows has nothing to stay for");
        assert_eq!(pinned(900.0), Some((6, 900.0)));
    }

    #[test]
    fn a_row_knows_its_header() {
        let rows = StickyRows::new([2, 5]);
        let above = [0, 2, 3, 4, 5, 9].map(|row| rows.above(row));
        assert_eq!(above, [None, None, Some(2), Some(2), None, Some(5)]);
    }
}
