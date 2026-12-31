use zelazo_app::Element;
use zelazo_ir::{Dimension, Edges, LayoutStyle, NodeKey, Position, Role, Size};

use crate::row_heights::RowHeights;

/// Up to here an `f32` holds every whole number.
const EXACT_UP_TO: f64 = 16_777_216.0;

/// The height (or the width) of the node that holds all rows of a list, `exact` high together: not less than they take.
pub fn content_height(exact: f64) -> f32 {
    let height = exact as f32;
    if exact > EXACT_UP_TO && f64::from(height) < exact {
        height.next_up()
    } else {
        height
    }
}

/// `LayoutStyle::scrolled_height` of the box that scrolls that node, with a padding of `padding` round it: only where
/// the node's own height does not tell the pixel.
pub fn scrolled_height(exact: f64, padding: f32) -> Option<f64> {
    let height = exact + 2.0 * f64::from(padding);
    (height > EXACT_UP_TO).then_some(height)
}

/// The height of a block of rows grows in steps of this many rows.
const ROWS_OF_ROOM: usize = 8;

/// The built rows of a long content, from `first` on. Far down a list of millions of rows no f32 can hold a row's
/// top, so the block sits at the f32 just above the true top of `first` and the small offsets of its rows carry the
/// rest; with the layout's f64 scrolling every row lands on its exact pixel.
pub struct RowBlock {
    top: f32,
    remainder: f32,
    first: usize,
    row_height: f32,
    /// Rows of the whole content, when the block may take room past its rows before its end.
    total: Option<usize>,
    left: f32,
}

impl RowBlock {
    pub fn new(first: usize, row_height: f32) -> Self {
        let exact = first as f64 * f64::from(row_height);
        let mut top = exact as f32;
        if f64::from(top) > exact {
            top = top.next_down();
        }
        Self {
            top,
            remainder: (exact - f64::from(top)) as f32,
            first,
            row_height,
            total: None,
            left: 0.0,
        }
    }

    /// A block over the rows `range` of `heights`, and the top of each of them inside it. Rows of different heights
    /// cannot be told apart by their number, so the block's height is what they add up to.
    pub fn spanning(heights: &RowHeights, range: std::ops::Range<usize>) -> (Self, Vec<f32>) {
        let exact = heights.top(range.start);
        let mut top = exact as f32;
        if f64::from(top) > exact {
            top = top.next_down();
        }
        let remainder = (exact - f64::from(top)) as f32;
        let tops = range
            .clone()
            .map(|index| (heights.top(index) - exact) as f32 + remainder)
            .collect();
        let height = (heights.top(range.end) - exact) as f32;
        let block = Self {
            top,
            remainder,
            first: range.start,
            row_height: height / range.len().max(1) as f32,
            total: None,
            left: 0.0,
        };
        (block, tops)
    }

    /// The content has `total` rows: before its end the block keeps its size while the list scrolls on (see
    /// [`Self::element_of_rows`]).
    #[must_use]
    pub fn within(mut self, total: usize) -> Self {
        self.total = Some(total);
        self
    }

    /// Starts the block at `left` of the content, as rows scrolled far sideways need: what is inside counts from there.
    /// Only a value an `f32` holds exactly.
    #[must_use]
    pub(crate) fn beside(mut self, left: f64) -> Self {
        self.left = left as f32;
        self
    }

    /// Where row `index` starts inside the block.
    pub fn row_top(&self, index: usize) -> f32 {
        index.saturating_sub(self.first) as f32 * self.row_height + self.remainder
    }

    /// Where a place of the whole content is inside the block.
    pub fn place(&self, y: f64) -> f32 {
        (y - f64::from(self.top)) as f32
    }

    pub fn element<Msg: 'static>(&self, key: impl Into<NodeKey>, rows: Vec<Element<Msg>>) -> Element<Msg> {
        let count = rows.len();
        self.element_of_rows(key, rows, count)
    }

    /// The block of `children` that take `rows` rows together (a child can be several rows high). Before the end of
    /// a content `within` names it has room for a few rows more and for any remainder at its top, so its size stays
    /// the same while the list scrolls on and the number of rows on screen goes up and down by one: a row's solved
    /// layout, which depends on the size of the block it is in, is kept while the row is on screen.
    pub fn element_of_rows<Msg: 'static>(
        &self,
        key: impl Into<NodeKey>,
        children: Vec<Element<Msg>>,
        rows: usize,
    ) -> Element<Msg> {
        let slack = self.top.next_up() - self.top;
        let padded = rows.next_multiple_of(ROWS_OF_ROOM);
        let before_the_end = self.total.is_some_and(|total| self.first + padded < total);
        let (rows, room) = if before_the_end && slack <= self.row_height {
            (padded, slack)
        } else {
            (rows, self.remainder)
        };
        let height = rows as f32 * self.row_height + room;
        Element::new(key, Role::Group)
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(self.top),
                    left: Some(self.left),
                    right: Some(0.0),
                    bottom: None,
                },
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(height),
                },
                ..LayoutStyle::default()
            })
            .with_children(children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_top_plus_a_row_offset_is_the_exact_row_top() {
        let block = RowBlock::new(9_876_541, 20.0);
        let top = f64::from(block.top) + f64::from(block.row_top(9_876_543));
        assert_eq!(top, 9_876_543.0 * 20.0);
        assert!(block.remainder >= 0.0 && block.remainder < 16.0, "{}", block.remainder);
        assert_eq!(
            RowBlock::new(3, 20.0).row_top(4),
            20.0,
            "near the top nothing is left over"
        );
    }

    #[test]
    fn a_block_keeps_its_height_while_it_scrolls_and_fits_the_content_at_the_end() {
        let height = |block: RowBlock, rows: usize| {
            let built = block.element::<()>(
                "rows".to_owned(),
                (0..rows).map(|i| Element::container(format!("r{i}"))).collect(),
            );
            match built.build().node.layout.size.height {
                Dimension::Px(height) => height,
                other => panic!("{other:?}"),
            }
        };
        let heights: Vec<f32> = [(1000, 37), (1015, 38), (1031, 37), (9_876_541, 38)]
            .map(|(first, rows)| height(RowBlock::new(first, 26.0).within(10_000_000), rows))
            .into();
        assert!(
            heights
                .windows(2)
                .take(2)
                .all(|pair| pair[0].to_bits() == pair[1].to_bits()),
            "{heights:?}"
        );
        assert!(heights[0] >= 38.0 * 26.0, "{heights:?}");
        assert_eq!(
            height(RowBlock::new(9_999_963, 26.0).within(10_000_000), 37),
            37.0 * 26.0 + RowBlock::new(9_999_963, 26.0).remainder
        );
        assert_eq!(
            height(RowBlock::new(1000, 26.0), 37),
            37.0 * 26.0,
            "without the total, the rows alone"
        );
    }
}
