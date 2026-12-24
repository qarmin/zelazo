//! What a node shows inside its box, as an operation: a text, a picture, a line, a gradient or a canvas.

use zelazo_ir::{Diagnostic, Diagnostics, Node, Primitive, TextContent, WritingDirection};
use zelazo_layout::{NodeLayout, Rect};
use zelazo_theme::{Color, ResolvedStyle};

use crate::{
    Radii,
    op::{Op, Turning, polyline_bounds},
    text_op::{Defaults, text_op},
};

/// What a node shows inside its box.
pub(super) fn content_op(
    source: &Node,
    (rect, radii): (Rect, Radii),
    style: &ResolvedStyle,
    defaults: &Defaults<'_>,
    found: &mut Diagnostics,
    (placed, direction): (&NodeLayout, Option<WritingDirection>),
) -> Option<Op> {
    let theme = defaults.theme;
    match &source.kind {
        Primitive::Text(content) => text_op(source, content, rect, (style, defaults), (placed, found, direction)),
        Primitive::Image(picture) => Some(Op::Image {
            rect,
            source: picture.name().to_owned(),
            fit: source.style.effects.fit.unwrap_or_default(),
            tint: match style.foreground {
                Some(color) => color,
                None if picture.is_mask() => default_token(defaults.foreground(), placed, found)?,
                None => Color::white(),
            },
            sampling: source.style.effects.sampling.unwrap_or_default(),
        }),
        Primitive::Video(stream) => Some(Op::Video {
            rect,
            source: stream.clone(),
            fit: source.style.effects.fit.unwrap_or_default(),
            tint: Color::white(),
            sampling: source.style.effects.sampling.unwrap_or_default(),
        }),
        // Width 0 is a shape drawn only by its fill.
        Primitive::Polyline(line) if line.width <= 0.0 => None,
        Primitive::Polyline(line) => {
            let color = style
                .foreground
                .or_else(|| default_token(defaults.foreground(), placed, found))?;
            let points = line.placed([rect.x, rect.y], [rect.width, rect.height]);
            Some(Op::Polyline {
                rect: polyline_bounds(&points, line.width),
                points,
                width: line.width,
                closed: line.closed,
                breaks: line.breaks.clone(),
                cap: line.cap,
                dash: line.dash,
                color,
                turning: line.spin.map(|spin| Turning {
                    center: [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0],
                    width: rect.width,
                    spin,
                }),
            })
        }
        Primitive::Gradient(gradient) => {
            let tokens = std::iter::once(&gradient.from)
                .chain(&gradient.via)
                .chain([&gradient.to]);
            let stops = tokens
                .map(|token| default_token(theme.color(token), placed, found))
                .collect::<Option<Vec<_>>>()?;
            Some(Op::Gradient {
                rect,
                radii,
                stops,
                angle: gradient.angle_degrees(),
                shape: gradient.shape,
            })
        }
        Primitive::Canvas(source) => Some(Op::Canvas {
            rect,
            source: source.clone(),
            tint: Color::white(),
        }),
        _ => None,
    }
}

pub(crate) fn default_token<T>(
    result: Result<T, Diagnostic>,
    placed: &NodeLayout,
    found: &mut Diagnostics,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(problem) => {
            found.push(problem.at(&placed.path));
            None
        }
    }
}

/// A message id stands in for its text until translations are resolved.
pub(crate) fn text_of(content: &TextContent) -> Option<&str> {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => Some(text),
        _ => None,
    }
}
