//! What the drawing demos share: a dark box to draw in, lines and dots placed in it by their coordinates.

use zelazo_app::Element;
use zelazo_ir::{
    Dimension, Edges, Effects, LayoutStyle, Overflow, Polyline, Position, Size, Style,
    tokens::{color, radius},
};

pub const BACKGROUND: &str = color::BACKGROUND;
pub const STROKE: &str = color::ACCENT;

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

pub fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: px(width, height),
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

/// A box `width` by `height` filled dark, whose children are placed absolutely inside it and cut at its edges.
pub fn stage<Msg: 'static>(key: &str, width: f32, height: f32, layers: Vec<Element<Msg>>) -> Element<Msg> {
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..sized(width, height)
        })
        .style(Style {
            fill: Some(BACKGROUND.into()),
            border: Some(color::BORDER.into()),
            radius: Some(radius::SM.into()),
            ..Style::default()
        })
        .with_children(layers)
}

fn absolute(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(0.0),
            left: Some(0.0),
            right: None,
            bottom: None,
        },
        ..sized(width, height)
    }
}

/// A line through `points` (in the stage's coordinates) in `color` (a theme token or a literal such as `#50beff`) at `opacity` percent.
pub fn stroke<Msg>(key: &str, line: Polyline, width: f32, height: f32, color: &str, opacity: u8) -> Element<Msg> {
    Element::line(key.to_owned(), line)
        .layout(absolute(width, height))
        .style(Style {
            foreground: Some(color.to_owned().into()),
            effects: Effects {
                opacity: Some(opacity),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        })
}

/// A round handle of `radius` centred at (`x`, `y`).
pub fn dot<Msg>(key: &str, x: f32, y: f32, radius: f32, color: &str) -> Element<Msg> {
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(y - radius),
                left: Some(x - radius),
                right: None,
                bottom: None,
            },
            ..sized(2.0 * radius, 2.0 * radius)
        })
        .style(Style {
            fill: Some(color.to_owned().into()),
            radius: Some(zelazo_ir::tokens::radius::FULL.into()),
            ..Style::default()
        })
}
