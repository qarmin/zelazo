use std::{ops::Range, sync::Arc};

use zelazo_app::ViewCx;

/// The heights of the rows of a `virtual_list` whose rows differ (a tag list with group headers): built once from all
/// the heights, cheap to clone, and asked for a row's top by index and for the rows in view by binary search, so a
/// million rows cost as much per frame as twenty.
#[derive(Clone, Debug, PartialEq)]
pub struct RowHeights {
    /// `tops[i]` is where row `i` starts and the last entry is the height of all of them.
    tops: Arc<[f64]>,
    /// How much higher than in `tops` each row is.
    grown: f64,
}

impl Default for RowHeights {
    fn default() -> Self {
        Self::new([])
    }
}

impl RowHeights {
    pub fn new(heights: impl IntoIterator<Item = f32>) -> Self {
        let mut sum = 0.0_f64;
        let tops: Vec<f64> = std::iter::once(0.0)
            .chain(heights.into_iter().map(|height| {
                sum += f64::from(height.max(0.0));
                sum
            }))
            .collect();
        Self::from_tops(tops.into())
    }

    /// Of rows that hold one line of text each: every one as much higher as the user's larger text needs, as
    /// `ViewCx::line_box` makes one height. It costs nothing, so the state keeps the heights of the theme's own size of text
    /// and the view calls this in every build.
    #[must_use]
    pub fn of_lines(&self, cx: &ViewCx) -> Self {
        Self {
            tops: Arc::clone(&self.tops),
            grown: self.grown + f64::from(cx.line_box(0.0)),
        }
    }

    /// From where each row starts and, last, where the last one ends.
    pub(crate) fn from_tops(tops: Arc<[f64]>) -> Self {
        Self { tops, grown: 0.0 }
    }

    pub fn count(&self) -> usize {
        self.tops.len() - 1
    }

    /// The height of all the rows together.
    pub fn total(&self) -> f64 {
        self.start(self.count())
    }

    /// Where row `index` starts; the end of the last row for an index past it.
    pub fn top(&self, index: usize) -> f64 {
        self.start(index.min(self.count()))
    }

    fn start(&self, index: usize) -> f64 {
        self.tops.get(index).copied().unwrap_or(0.0) + index as f64 * self.grown
    }

    /// The first of the rows in `range` whose start `before` is not true of any more.
    fn first_past(&self, mut range: Range<usize>, before: impl Fn(f64) -> bool) -> usize {
        while range.start < range.end {
            let middle = range.start + range.len() / 2;
            if before(self.start(middle)) {
                range.start = middle + 1;
            } else {
                range.end = middle;
            }
        }
        range.start
    }

    pub fn height(&self, index: usize) -> f32 {
        (self.top(index + 1) - self.top(index)) as f32
    }

    /// The row at `y` of the content; `None` before the first and after the last one.
    pub fn at(&self, y: f64) -> Option<usize> {
        if !(y >= 0.0 && y < self.total()) {
            return None;
        }
        self.first_past(0..self.tops.len(), |top| top <= y).checked_sub(1)
    }

    /// The rows the span from `start` to `end` of the content crosses.
    pub(crate) fn crossed(&self, start: f64, end: f64) -> Range<usize> {
        let count = self.count();
        let past = self.first_past(0..count, |top| top < end);
        let first = self.first_past(1..count + 1, |bottom| bottom <= start) - 1;
        first.min(past)..past
    }

    /// The rows on screen or within `overscan` rows of it, for a viewport `viewport` high scrolled to `offset`.
    pub fn visible(&self, viewport: f64, offset: f64, overscan: usize) -> Range<usize> {
        let count = self.count();
        if count == 0 || !viewport.is_finite() || !offset.is_finite() {
            return 0..0;
        }
        let offset = offset.clamp(0.0, (self.total() - viewport).max(0.0));
        let first = self.first_past(0..count, |top| top <= offset).saturating_sub(1);
        let end = self.first_past(0..count, |top| top < offset + viewport.max(0.0));
        first.saturating_sub(overscan).min(count)..end.saturating_add(overscan).min(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights() -> RowHeights {
        RowHeights::new([28.0, 64.0, 28.0, 28.0, 64.0])
    }

    #[test]
    fn tops_and_heights_follow_the_rows() {
        let heights = heights();
        assert_eq!((heights.count(), heights.total()), (5, 212.0));
        assert_eq!(
            (heights.top(0), heights.top(2), heights.top(5), heights.top(9)),
            (0.0, 92.0, 212.0, 212.0)
        );
        assert_eq!(heights.height(1), 64.0);
    }

    #[test]
    fn rows_of_lines_grow_with_the_text_of_the_user() {
        let theme = zelazo_theme::Theme::dark();
        let scale = zelazo_theme::TextScale::new(1.5).expect("a scale");
        let cx = ViewCx::new(theme.with_text_scale(scale));
        let grown = heights().of_lines(&cx);
        let by = cx.line_box(0.0);
        assert!(by > 0.0);
        assert_eq!(grown.height(1), 64.0 + by);
        assert_eq!(grown.total(), 212.0 + 5.0 * f64::from(by));
        assert_eq!(grown.at(f64::from(28.0 + by)), Some(1));
        assert_eq!(grown.crossed(0.0, f64::from(28.0 + by) + 1.0), 0..2);
        assert_eq!(grown.visible(f64::from(28.0 + by), 0.0, 0), 0..1);
        assert_eq!(heights().of_lines(&ViewCx::default()), heights());
    }

    #[test]
    fn the_rows_in_view_are_found_by_their_tops() {
        let heights = heights();
        assert_eq!(heights.visible(50.0, 0.0, 0), 0..2);
        assert_eq!(heights.visible(50.0, 30.0, 0), 1..2);
        assert_eq!(heights.visible(50.0, 30.0, 1), 0..3);
        assert_eq!(
            heights.visible(50.0, 1000.0, 0),
            4..5,
            "scrolled past the end is held at the end"
        );
        assert_eq!(RowHeights::new([]).visible(50.0, 0.0, 2), 0..0);
    }
}
