use zelazo_app::Element;
use zelazo_ir::{
    Dimension, Edges, LayoutStyle, NodeKey, Size, Style,
    tokens::{color, radius},
};

use super::{Room, Series, absolute};
use crate::style::{boxed, colored};

/// What stands for a value of x and of y.
pub(super) type Texts<'a> = (&'a dyn Fn(f64) -> String, &'a dyn Fn(f64) -> String);
pub(super) type Scale<'a> = (&'a dyn Fn(f64) -> f32, &'a dyn Fn(f64) -> f32);

/// Under the pointer at data `x`: a vertical line, a dot on the nearest point of every series and their values.
pub(super) fn readout<Msg>(
    key: &str,
    series: &[Series],
    x: f64,
    (left, top, width, height): (f32, f32, f32, f32),
    (to_x, to_y): Scale<'_>,
    (read_x, read_y): Texts<'_>,
    (muted, room): (&Style, Room),
) -> Vec<Element<Msg>> {
    // The readout sits on a reading of the first series, not between two.
    let x = series
        .first()
        .and_then(|line| {
            line.points
                .iter()
                .map(|point| point.0)
                .filter(|px| px.is_finite())
                .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
        })
        .unwrap_or(x);
    let mut parts = Vec::new();
    let mut values = Vec::new();
    for (index, line) in series.iter().enumerate() {
        let nearest = line
            .points
            .iter()
            .filter(|(px, py)| px.is_finite() && py.is_finite())
            .min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()));
        if let Some(&(px, py)) = nearest {
            parts.push(
                Element::polyline(
                    NodeKey::formatted(format_args!("{key}-readout-dot-{index}")),
                    vec![[to_x(px), to_y(py)]],
                    8.0,
                )
                .layout(absolute(left, top, width, height))
                .style(Style {
                    foreground: Some(line.color.clone()),
                    ..Style::default()
                }),
            );
            values.push(format!("{} {}", line.name, read_y(py)));
        }
    }
    let at = to_x(x).clamp(0.0, width);
    parts.insert(
        0,
        Element::container(NodeKey::formatted(format_args!("{key}-readout-line")))
            .layout(absolute(left + at, top, 1.0, height))
            .style(colored(Some(color::ON_SURFACE_MUTED), None)),
    );
    let label = format!("{}: {}", read_x(x), values.join(", "));
    let label_width = (label.chars().count() as f32 * room.char + 16.0).min(width);
    let label_left = if at + 8.0 + label_width <= width {
        at + 8.0
    } else {
        (at - 8.0 - label_width).max(0.0)
    };
    parts.push(
        Element::container(NodeKey::formatted(format_args!("{key}-readout")))
            .layout(LayoutStyle {
                padding: Edges::symmetric(2.0, 6.0),
                size: Size {
                    width: Dimension::Px(label_width),
                    height: Dimension::Auto,
                },
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(room.readout),
                },
                ..absolute(left + label_left, top + 4.0, label_width, room.readout)
            })
            .style(boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM))
            .child(Element::text(NodeKey::formatted(format_args!("{key}-readout-text")), label).style(muted.clone())),
    );
    parts
}
