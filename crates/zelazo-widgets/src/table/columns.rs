//! Which columns a table shows, where, and how wide.

use super::{Table, body_key};
use crate::table_state::TableColumn;

/// A column where it is shown.
pub(super) struct Place<'a> {
    /// Its place in the columns of the application.
    pub index: usize,
    pub column: &'a TableColumn,
    pub width: f32,
    /// How far it begins from the edge the text runs from, inside the scrolled content.
    pub start: f32,
    /// The marks of a tree are in it.
    pub first: bool,
    /// The scroll bar of the rows lies over its far edge.
    pub last: bool,
}

impl<'a> Table<'a> {
    pub(super) fn total_width(&self) -> f32 {
        self.shown().last().map_or(0.0, |place| place.start + place.width)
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
                    first: false,
                    last: false,
                })
            })
            .collect();
        if let Some(place) = places.first_mut() {
            place.first = true;
        }
        if let Some(place) = places.last_mut() {
            place.last = true;
        }
        places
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
