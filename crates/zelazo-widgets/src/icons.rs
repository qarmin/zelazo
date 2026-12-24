use zelazo_app::Element;
use zelazo_ir::{Edges, LayoutStyle, NodeKey, Polyline, Position, tokens::color};

use crate::style::{colored, px};

/// Stroked icons drawn as lines, so no font has to carry them.
#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Close,
    ChevronLeft,
    ChevronRight,
    /// Two chevrons: further than one.
    ChevronsLeft,
    ChevronsRight,
    ChevronUp,
    ChevronDown,
    Minimize,
    Maximize,
    /// Two overlapping windows: restores a maximized window.
    Restore,
    /// Three short lines, one under another: takes hold of a row to move it.
    Grip,
    /// Two slanting lines in the bottom right corner: takes hold of the corner of a box to resize it.
    CornerRight,
    CornerLeft,
    Check,
}

const STROKE_RATIO: f32 = 0.12;

impl Glyph {
    /// The strokes in a unit square.
    fn strokes(self) -> &'static [&'static [[f32; 2]]] {
        match self {
            Self::Close => &[&[[0.25, 0.25], [0.75, 0.75]], &[[0.75, 0.25], [0.25, 0.75]]],
            Self::ChevronLeft => &[&[[0.62, 0.22], [0.34, 0.5], [0.62, 0.78]]],
            Self::ChevronRight => &[&[[0.38, 0.22], [0.66, 0.5], [0.38, 0.78]]],
            Self::ChevronsLeft => &[
                &[[0.46, 0.22], [0.18, 0.5], [0.46, 0.78]],
                &[[0.78, 0.22], [0.5, 0.5], [0.78, 0.78]],
            ],
            Self::ChevronsRight => &[
                &[[0.22, 0.22], [0.5, 0.5], [0.22, 0.78]],
                &[[0.54, 0.22], [0.82, 0.5], [0.54, 0.78]],
            ],
            Self::ChevronUp => &[&[[0.22, 0.62], [0.5, 0.34], [0.78, 0.62]]],
            Self::ChevronDown => &[&[[0.22, 0.38], [0.5, 0.66], [0.78, 0.38]]],
            Self::Minimize => &[&[[0.25, 0.7], [0.75, 0.7]]],
            Self::Maximize => &[&[[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75], [0.25, 0.25]]],
            Self::Restore => &[
                &[[0.22, 0.38], [0.62, 0.38], [0.62, 0.78], [0.22, 0.78], [0.22, 0.38]],
                &[[0.38, 0.38], [0.38, 0.22], [0.78, 0.22], [0.78, 0.62], [0.62, 0.62]],
            ],
            Self::Grip => &[
                &[[0.2, 0.28], [0.8, 0.28]],
                &[[0.2, 0.5], [0.8, 0.5]],
                &[[0.2, 0.72], [0.8, 0.72]],
            ],
            Self::CornerRight => &[&[[0.25, 0.8], [0.8, 0.25]], &[[0.55, 0.8], [0.8, 0.55]]],
            Self::CornerLeft => &[&[[0.2, 0.25], [0.75, 0.8]], &[[0.2, 0.55], [0.45, 0.8]]],
            Self::Check => &[&[[0.2, 0.52], [0.42, 0.74], [0.8, 0.28]]],
        }
    }
}

/// A `side` x `side` box holding the glyph in the muted foreground colour.
pub(crate) fn glyph<Msg>(key: &str, glyph: Glyph, side: f32) -> Element<Msg> {
    let strokes = glyph.strokes().iter().enumerate().map(|(index, points)| {
        Element::line(
            NodeKey::joined(key, &format!("-stroke-{index}")),
            Polyline::new(
                points.iter().map(|[x, y]| [x * side, y * side]).collect(),
                side * STROKE_RATIO,
            ),
        )
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(0.0),
                left: Some(0.0),
                right: None,
                bottom: None,
            },
            size: px(side, side),
            ..LayoutStyle::default()
        })
        .style(colored(None, Some(color::ON_SURFACE_MUTED)))
    });
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            size: px(side, side),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(strokes)
}

/// An empty box of the size of a glyph, keeping the alignment of rows that have none.
pub(crate) fn blank<Msg>(key: &str, side: f32) -> Element<Msg> {
    Element::container(key.to_owned()).layout(LayoutStyle {
        size: px(side, side),
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}
