use zelazo_app::Element;
use zelazo_ir::{
    Edges, LayoutStyle, NodeKey, Style,
    tokens::{color, radius},
};

use super::{Series, absolute};
use crate::style::{boxed, colored};

pub(super) type Scale<'a> = (&'a dyn Fn(f64) -> f32, &'a dyn Fn(f64) -> f32);

/// Under the pointer at data `x`: a vertical line, a dot on the nearest point of every series and their values.
pub(super) fn readout<Msg>(
    key: &str,
    series: &[Series],
    x: f64,
    (left, top, width, height): (f32, f32, f32, f32),
    (to_x, to_y): Scale<'_>,
    muted: &Style,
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
            values.push(format!("{} {}", line.name, short(py)));
        }
    }
    let at = to_x(x).clamp(0.0, width);
    parts.insert(
        0,
        Element::container(NodeKey::formatted(format_args!("{key}-readout-line")))
            .layout(absolute(left + at, top, 1.0, height))
            .style(colored(Some(color::ON_SURFACE_MUTED), None)),
    );
    let label = format!("{}: {}", short(x), values.join(", "));
    let label_width = (label.chars().count() as f32 * 6.5 + 16.0).min(width);
    let label_left = if at + 8.0 + label_width <= width {
        at + 8.0
    } else {
        (at - 8.0 - label_width).max(0.0)
    };
    parts.push(
        Element::container(NodeKey::formatted(format_args!("{key}-readout")))
            .layout(LayoutStyle {
                padding: Edges::symmetric(2.0, 6.0),
                ..absolute(left + label_left, top + 4.0, label_width, 22.0)
            })
            .style(boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM))
            .child(Element::text(NodeKey::formatted(format_args!("{key}-readout-text")), label).style(muted.clone())),
    );
    parts
}

/// One decimal at most: what a readout needs, without the noise of a measurement.
pub(super) fn short(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}
