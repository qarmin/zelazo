/// How far content taller (or wider) than its viewport can be scrolled. In f64 like scroll offsets: a list of millions
/// of rows is hundreds of millions of pixels tall.
pub fn max_offset(content: f64, viewport: f64) -> f64 {
    (content - viewport).max(0.0)
}

/// Keeps an offset inside `0..=max_offset`; a NaN or infinite offset becomes 0 instead of poisoning the layout.
pub fn clamp_offset(offset: f64, content: f64, viewport: f64) -> f64 {
    if offset.is_finite() {
        offset.clamp(0.0, max_offset(content, viewport))
    } else {
        0.0
    }
}

pub fn scroll_by(offset: f64, delta: f64, content: f64, viewport: f64) -> f64 {
    clamp_offset(offset + delta, content, viewport)
}

/// The rows of a uniform list that are on screen or within `overscan` rows of it: `first..end`, never past `count`.
/// Only these need to exist as nodes, which is what keeps a list of a million rows as cheap as a list of twenty.
pub fn visible_rows(
    count: usize,
    row_height: f64,
    viewport: f64,
    offset: f64,
    overscan: usize,
) -> std::ops::Range<usize> {
    if count == 0 || !(row_height.is_finite() && row_height > 0.0) || !viewport.is_finite() {
        return 0..0;
    }
    let offset = clamp_offset(offset, count as f64 * row_height, viewport);
    let first = (offset / row_height).floor() as usize;
    let last = ((offset + viewport.max(0.0)) / row_height).ceil() as usize;
    first.saturating_sub(overscan).min(count)..last.saturating_add(overscan).min(count)
}

/// The smallest scroll that shows the whole item; an item larger than the viewport is aligned to its start.
pub fn ensure_visible(offset: f64, item_start: f64, item_len: f64, content: f64, viewport: f64) -> f64 {
    let item_end = item_start + item_len;
    let target = if item_len >= viewport || item_start < offset {
        item_start
    } else if item_end > offset + viewport {
        item_end - viewport
    } else {
        offset
    };
    clamp_offset(target, content, viewport)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_rows_cover_the_viewport_plus_overscan_and_never_pass_the_ends() {
        assert_eq!(visible_rows(1000, 20.0, 100.0, 0.0, 0), 0..5);
        assert_eq!(visible_rows(1000, 20.0, 100.0, 50.0, 0), 2..8);
        assert_eq!(visible_rows(1000, 20.0, 100.0, 50.0, 2), 0..10);
        assert_eq!(visible_rows(1000, 20.0, 100.0, 1e9, 3), 992..1000);
        assert_eq!(visible_rows(3, 20.0, 100.0, 0.0, 5), 0..3);
    }

    #[test]
    fn visible_rows_of_nothing_or_bad_numbers_is_empty() {
        assert_eq!(visible_rows(0, 20.0, 100.0, 0.0, 1), 0..0);
        assert_eq!(visible_rows(10, 0.0, 100.0, 0.0, 1), 0..0);
        assert_eq!(visible_rows(10, f64::NAN, 100.0, 0.0, 1), 0..0);
        assert_eq!(visible_rows(10, 20.0, f64::NAN, 0.0, 1), 0..0);
        assert_eq!(visible_rows(10, 20.0, 100.0, f64::NAN, 0), 0..5);
    }

    #[test]
    fn content_that_fits_cannot_scroll() {
        assert_eq!(max_offset(100.0, 200.0), 0.0);
        assert_eq!(clamp_offset(50.0, 100.0, 200.0), 0.0);
    }

    #[test]
    fn offsets_are_clamped_to_the_scrollable_range_and_bad_numbers_reset() {
        assert_eq!(clamp_offset(-5.0, 1000.0, 300.0), 0.0);
        assert_eq!(clamp_offset(9999.0, 1000.0, 300.0), 700.0);
        assert_eq!(clamp_offset(f64::NAN, 1000.0, 300.0), 0.0);
        assert_eq!(clamp_offset(f64::INFINITY, 1000.0, 300.0), 0.0);
        assert_eq!(scroll_by(690.0, 50.0, 1000.0, 300.0), 700.0);
        assert_eq!(scroll_by(10.0, -50.0, 1000.0, 300.0), 0.0);
    }

    #[test]
    fn ensure_visible_scrolls_the_least_that_reveals_the_item() {
        assert_eq!(
            ensure_visible(100.0, 150.0, 40.0, 1000.0, 300.0),
            100.0,
            "already visible"
        );
        assert_eq!(
            ensure_visible(100.0, 50.0, 40.0, 1000.0, 300.0),
            50.0,
            "above: align its top"
        );
        assert_eq!(
            ensure_visible(100.0, 380.0, 40.0, 1000.0, 300.0),
            120.0,
            "below: align its bottom"
        );
        assert_eq!(
            ensure_visible(0.0, 400.0, 500.0, 1000.0, 300.0),
            400.0,
            "taller than the viewport: align its top"
        );
        assert_eq!(
            ensure_visible(0.0, 990.0, 40.0, 1000.0, 300.0),
            700.0,
            "never past the end of the content"
        );
    }
}
