use zelazo_app::Element;
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Size, Style, tokens::color};

use crate::{selection_band::Band, style::token};

/// What is drawn over the rows of a list.
#[derive(Clone, Copy, Default)]
pub(crate) struct Marks<'a> {
    pub band: Option<&'a Band>,
    /// The place between two rows where what is dragged would land.
    pub gap: Option<usize>,
}

pub(crate) const GAP_LINE: f32 = 2.0;

pub(crate) fn gap_line<Msg: 'static>(key: String, top: f32) -> Element<Msg> {
    Element::container(key)
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(top),
                left: Some(0.0),
                right: Some(0.0),
                bottom: None,
            },
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(GAP_LINE),
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(token(color::ACCENT)),
            ..Style::default()
        })
}
