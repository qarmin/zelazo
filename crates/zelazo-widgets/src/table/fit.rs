//! How wide a column has to be for what is in it.

use zelazo_app::Element;
use zelazo_behavior::visible_rows;
use zelazo_ir::{Dimension, Edges, Position, Room};

use super::{Table, body_key};

/// The width a double click on the edge of a column gives it.
#[derive(Clone, Copy)]
pub(super) struct Fitted {
    /// Its place in the columns of the application.
    pub column: usize,
    pub width: f32,
}

impl Table<'_> {
    /// The width of the column whose edge the pointer is on that shows its title and its cells in sight whole, no
    /// wider than the table. Only for that column: measuring costs a layout of every cell in sight in every build.
    pub(super) fn fitted<Msg: 'static>(
        &self,
        cells: &impl Fn(&Self, usize, Option<usize>) -> Vec<Element<Msg>>,
        scroll_y: f64,
    ) -> Option<Fitted> {
        if self.disabled || self.whole_rows {
            return None;
        }
        let (shown, sight) = (self.shown(), self.sight());
        let place = shown
            .iter()
            .filter(|place| sight.is_none_or(|sight| place.is_in(sight)))
            .find(|place| self.cx.is_hovered(self.grip_key(place.column).as_str()))?;
        let index = place.index;
        let viewport = f64::from(self.rows_viewport());
        let rows = visible_rows(self.count, f64::from(self.rows.row), viewport, scroll_y, 0);
        let title = self.natural_width(self.title_cell::<Msg>(place))?;
        let widest = rows
            .filter_map(|row| self.natural_width(cells(self, row, Some(index)).pop()?))
            .fold(title, f32::max);
        let room = self.cx.viewport(body_key(&self.key).as_str());
        Some(Fitted {
            column: index,
            width: widest.ceil().min(room.map_or(f32::INFINITY, |room| room.width)),
        })
    }

    fn natural_width<Msg: 'static>(&self, mut cell: Element<Msg>) -> Option<f32> {
        cell = cell.map_node(|mut node| {
            node.layout.position = Position::Relative;
            node.layout.inset = Edges::default();
            node.layout.size.width = Dimension::Auto;
            node
        });
        self.cx.measure(&cell, Room::Unlimited).map(|size| size.width)
    }
}
