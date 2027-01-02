use zelazo_app::Element;
use zelazo_ir::{Dimension, Edges, LayoutStyle, NodeKey, Polyline, Position, Role, Size, State, Style, Token, Value};

use super::{
    AREA_OPACITY,
    scale::{extent, fraction},
};

const LINE: f32 = 1.5;

/// A line of readings without axes, as high as a line of text or a small tile: beside a number, in a cell of a table,
/// one for each core of a processor. The readings stand at even steps from the left edge to the right one, over
/// `covers` (the least and the largest reading there can be) or over what they are when it is `None`. It fills the box
/// it is given (a width, a height, `Element::grow`), whose value for a test and a screen reader is the last reading.
/// A reading that is missing (NaN) keeps its step and the line goes past it: a chart of the last minute that has only
/// ten seconds yet begins with the missing ones.
pub fn sparkline<Msg>(
    key: &str,
    name: impl Into<String>,
    values: impl IntoIterator<Item = f64>,
    color: impl Into<Token>,
    covers: Option<(f64, f64)>,
) -> Element<Msg> {
    let color = color.into();
    let values: Vec<f64> = values.into_iter().collect();
    let (low, high) = covers.unwrap_or_else(|| extent(values.iter().copied()));
    let steps = values.len().saturating_sub(1).max(1) as f32;
    let points: Vec<[f32; 2]> = values
        .iter()
        .enumerate()
        .filter(|(_, value)| value.is_finite())
        .map(|(index, value)| {
            let up = fraction(*value, low, high).clamp(0.0, 1.0) as f32;
            [index as f32 / steps, 1.0 - up]
        })
        .collect();
    let mut outline = points.clone();
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        outline.extend([[last[0], 1.0], [first[0], 1.0]]);
    }
    let area = Element::line(NodeKey::joined(key, "-area"), Polyline::new(outline, 0.0).in_box())
        .layout(inside())
        .style(Style {
            fill: Some(Token::new(format!("{}/{AREA_OPACITY}", color.as_str()))),
            ..Style::default()
        });
    let line = Element::line(NodeKey::joined(key, "-line"), Polyline::new(points, LINE).in_box())
        .layout(inside())
        .style(Style {
            foreground: Some(color),
            ..Style::default()
        });
    Element::new(key, Role::Group)
        .named(name.into())
        .state(State {
            value: values
                .iter()
                .rfind(|value| value.is_finite())
                .map(|value| Value::Number(*value)),
            ..State::default()
        })
        .with_children([area, line])
}

/// Half a line from every edge, which a reading at the edge would reach over.
fn inside() -> LayoutStyle {
    let edge = Some(LINE / 2.0);
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: edge,
            right: edge,
            bottom: edge,
            left: edge,
        },
        size: Size {
            width: Dimension::Auto,
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    }
}
