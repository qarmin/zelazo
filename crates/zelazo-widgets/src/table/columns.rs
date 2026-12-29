//! Which columns a table shows, where, and how wide.

use super::{Table, body_key, rows::NewPlace};
use crate::table_column::TableColumn;

/// A table no wider than this has the cells of every column built: they cost little, and the width of the table need not
/// be read, for which the view would be built once more.
const BUILT_WHOLE: f32 = 2400.0;

/// A column where it is shown.
pub(super) struct Place<'a> {
    /// Its place in the columns of the application.
    pub index: usize,
    pub column: &'a TableColumn,
    pub width: f32,
    /// How far it begins from the edge the text runs from, inside the scrolled content.
    pub start: f32,
    /// Where it is shown inside the scrolled content: a column that stands still goes along with the scrolling.
    pub at: f32,
    /// It stands still while the others scroll sideways.
    pub frozen: bool,
    /// The marks of a tree are in it.
    pub first: bool,
    /// The scroll bar of the rows lies over its far edge.
    pub last: bool,
}

impl Place<'_> {
    /// Whether it shows between these two places of the scrolled content.
    pub(super) fn is_in(&self, (from, to): (f32, f32)) -> bool {
        self.frozen || (self.start < to && self.start + self.width > from)
    }
}

impl<'a> Table<'a> {
    pub(super) fn total_width(&self) -> f32 {
        let per_part = self.per_part();
        self.columns_shown()
            .map(|(_, column)| column.shown_width(per_part))
            .sum()
    }

    /// The width every column is shown with, from the first shown to the last, for the rows of [`Self::build_rows`]
    /// when a column [grows](TableColumn::grows). Asked after [`Self::order`].
    pub fn shown_widths(&self) -> Vec<f32> {
        self.shown().iter().map(|place| place.width).collect()
    }

    /// The columns from the first shown to the last.
    pub(super) fn shown(&self) -> Vec<Place<'a>> {
        let per_part = self.per_part();
        let mut places: Vec<Place<'a>> = self
            .columns_shown()
            .scan(0.0, |end, (index, column)| {
                let (start, width) = (*end, column.shown_width(per_part));
                *end += width;
                Some(Place {
                    index,
                    column,
                    width,
                    start,
                    at: start,
                    frozen: false,
                    first: false,
                    last: false,
                })
            })
            .collect();
        if places.first().is_some_and(|place| place.column.frozen) {
            let scrolled = self.scrolled_on();
            for place in places.iter_mut().take_while(|place| place.column.frozen) {
                place.frozen = true;
                place.at += scrolled;
            }
        }
        if let Some(place) = places.first_mut() {
            place.first = true;
        }
        if let Some(place) = places.last_mut() {
            place.last = true;
        }
        places
    }

    /// How wide the columns that stand still are together.
    pub(super) fn still_width(&self) -> f32 {
        let shown = self.shown();
        let still = shown.iter().take_while(|place| place.frozen);
        still.last().map_or(0.0, |place| place.start + place.width)
    }

    /// How far the content is scrolled away from the edge the text runs from.
    pub(super) fn scrolled_on(&self) -> f32 {
        let body = body_key(&self.key);
        let x = self.cx.scroll(body.as_str()).x as f32;
        self.content_width_from_right().map_or(x, |content| {
            let body = self.cx.viewport(body.as_str());
            content - body.map_or(content, |body| body.width) - x
        })
    }

    /// The part of the scrolled content whose columns are built, from the edge the text runs from; `None` where all of
    /// them are.
    pub(super) fn sight(&self) -> Option<(f32, f32)> {
        if self.total_width() <= BUILT_WHOLE {
            return None;
        }
        let body = body_key(&self.key);
        let view = self.cx.viewport(body.as_str()).map_or(BUILT_WHOLE, |body| body.width);
        let from = match self.new_place() {
            Some(NewPlace { x: Some(x), .. }) => match self.content_width_from_right() {
                Some(content) => content - view - x as f32,
                None => x as f32,
            },
            _ => self.scrolled_on(),
        };
        Some((from, from + view))
    }

    fn columns_shown(&self) -> impl Iterator<Item = (usize, &'a TableColumn)> + use<'a> {
        let (columns, order) = (self.columns, self.order);
        let count = order.map_or(columns.len(), <[usize]>::len);
        (0..count)
            .filter_map(move |place| order.map_or(Some(place), |order| order.get(place).copied()))
            .filter_map(move |index| Some((index, columns.get(index)?)))
    }

    /// What a column gets for each of its parts of the width that is left; the width of the table is read only when a
    /// column grows, since the view is built again with it.
    pub(super) fn per_part(&self) -> f64 {
        let parts: f64 = self.columns_shown().map(|(_, column)| column.parts()).sum();
        if parts <= 0.0 {
            return 0.0;
        }
        let taken: f32 = self.columns_shown().map(|(_, column)| column.width).sum();
        let body = self.cx.viewport(body_key(&self.key).as_str());
        body.map_or(0.0, |body| f64::from((body.width - taken).max(0.0)) / parts)
    }
}
