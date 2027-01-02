//! Where the boxes of a table stand.

use zelazo_app::{Element, Space};
use zelazo_ir::{Align, Dimension, Edges, Justify, LayoutStyle, NodeKey, Overflow, Position, Size, WritingDirection};
use zelazo_layout::SCROLL_BAR;

use super::{Table, body_key, columns::Place};
use crate::direction::sides;

impl Table<'_> {
    /// A clipped box with room on the sides and its text centred vertically.
    pub(super) fn cell_box<Msg: 'static>(
        &self,
        key: NodeKey,
        place: &Place<'_>,
        start: f32,
        height: f32,
    ) -> Element<Msg> {
        let room = self.cx.space(Space::Sm);
        let beside_bar = place.last && place.column.align == Justify::End;
        let (left, right) = sides(self.cx, room, if beside_bar { room + SCROLL_BAR } else { room });
        Element::container(key).layout(LayoutStyle {
            padding: Edges {
                left,
                right,
                ..Edges::default()
            },
            align_items: Align::Center,
            justify: place.column.align,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            direction: self.cx.row_direction(),
            ..self.placed(start, place.width, height)
        })
    }

    /// A box `start` units from the edge the text runs from.
    pub(super) fn placed(&self, start: f32, width: f32, height: f32) -> LayoutStyle {
        let (left, right) = sides(self.cx, Some(start), None);
        LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(0.0),
                left,
                right,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            ..LayoutStyle::default()
        }
    }

    /// How wide the scrolled content is where the columns run from its right edge; `None` where they run from the left.
    pub(super) fn content_width_from_right(&self) -> Option<f32> {
        (self.cx.direction() == WritingDirection::Rtl).then(|| {
            let body = self.cx.viewport(body_key(&self.key).as_str());
            self.total_width().max(body.map_or(0.0, |body| body.width))
        })
    }
}
