use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, EventKind, FlexDirection, Justify, LayoutStyle, NodeKey, Position, Role, Size, Style,
    Token,
    tokens::{color, radius, typography},
};

use crate::style::{boxed, colored, token};

const Y_LABELS: f32 = 48.0;
const X_LABELS: f32 = 20.0;
const LEGEND: f32 = 22.0;
const LINE_WIDTH: f32 = 2.0;
/// Percent of a series color's opacity its area gets.
const AREA_OPACITY: u8 = 22;
/// Room right of the plot for half of the last x label, which is centred on its tick.
const RIGHT: f32 = 30.0;

/// One line of a chart: points in data units, drawn in `color` (a theme token or a literal such as `#00e5ff`).
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: String,
    pub points: Vec<(f64, f64)>,
    pub color: Token,
    /// Fills the area between the line and the bottom of the plot with a translucent shade of the color.
    pub area: bool,
}

impl Series {
    pub fn new(name: impl Into<String>, color: impl Into<Token>, points: Vec<(f64, f64)>) -> Self {
        Self {
            name: name.into(),
            points,
            color: color.into(),
            area: false,
        }
    }

    pub fn area(mut self) -> Self {
        self.area = true;
        self
    }
}

/// About `count` round values (steps of 1, 2 or 5 times a power of ten) that cover `min..=max`.
pub fn nice_ticks(min: f64, max: f64, count: usize) -> Vec<f64> {
    if !(min.is_finite() && max.is_finite()) {
        return Vec::new();
    }
    let (low, high) = if max > min { (min, max) } else { (min - 1.0, min + 1.0) };
    let raw = (high - low) / count.max(1) as f64;
    let magnitude = 10_f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * magnitude)
        .find(|step| *step >= raw)
        .unwrap_or(10.0 * magnitude);
    // Whole multiples of the step: adding steps up would collect rounding errors (0.20000000000000007).
    let (first, last) = ((low / step).floor() as i64, (high / step).ceil() as i64);
    (first..=last).map(|multiple| multiple as f64 * step).collect()
}

/// A tick value as short text: no trailing zeros, thousands as k.
pub fn tick_label(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded.abs() >= 10_000.0 && (rounded / 1000.0).fract() == 0.0 {
        return format!("{}k", rounded / 1000.0);
    }
    let text = format!("{rounded:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

fn absolute(left: f32, top: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(top),
            left: Some(left),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

/// Lines over a grid with round ticks on both axes and a legend; every series is a polyline node, so the tree holds
/// the drawn points and a test or an agent can read them.
pub fn line_chart<Msg>(cx: &ViewCx, key: &str, name: &str, series: &[Series], width: f32, height: f32) -> Element<Msg> {
    let all = series
        .iter()
        .flat_map(|s| s.points.iter().copied())
        .filter(|(x, y)| x.is_finite() && y.is_finite());
    let (mut x_min, mut x_max, mut y_min, mut y_max) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for (x, y) in all {
        (x_min, x_max, y_min, y_max) = (x_min.min(x), x_max.max(x), y_min.min(y), y_max.max(y));
    }
    if x_min > x_max {
        (x_min, x_max, y_min, y_max) = (0.0, 1.0, 0.0, 1.0);
    }
    let x_ticks = nice_ticks(x_min, x_max, 6);
    let y_ticks = nice_ticks(y_min, y_max, 5);
    let (x_low, x_high) = (
        x_ticks.first().copied().unwrap_or(0.0),
        x_ticks.last().copied().unwrap_or(1.0),
    );
    let (y_low, y_high) = (
        y_ticks.first().copied().unwrap_or(0.0),
        y_ticks.last().copied().unwrap_or(1.0),
    );
    let plot = (
        Y_LABELS,
        LEGEND,
        (width - Y_LABELS - RIGHT).max(1.0),
        (height - LEGEND - X_LABELS).max(1.0),
    );
    let to_x = |x: f64| ((x - x_low) / (x_high - x_low).max(f64::MIN_POSITIVE)) as f32 * plot.2;
    let to_y = |y: f64| plot.3 - ((y - y_low) / (y_high - y_low).max(f64::MIN_POSITIVE)) as f32 * plot.3;
    let muted = Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        typography: Some(token(typography::CAPTION)),
        ..Style::default()
    };
    let mut children = Vec::new();
    for (index, value) in y_ticks.iter().enumerate() {
        let y = plot.1 + to_y(*value);
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-grid-y-{index}")))
                .layout(absolute(plot.0, y, plot.2, 1.0))
                .style(colored(Some(color::BORDER), None)),
        );
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-tick-y-{index}")))
                .layout(LayoutStyle {
                    justify: Justify::End,
                    align_items: Align::Center,
                    padding: Edges {
                        right: cx.space(Space::Xs),
                        ..Edges::default()
                    },
                    ..absolute(0.0, y - 8.0, Y_LABELS, 16.0)
                })
                .child(
                    Element::text(
                        NodeKey::formatted(format_args!("{key}-tick-y-{index}-label")),
                        tick_label(*value),
                    )
                    .style(muted.clone()),
                ),
        );
    }
    for (index, value) in x_ticks.iter().enumerate() {
        let x = plot.0 + to_x(*value);
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-tick-x-{index}")))
                .layout(LayoutStyle {
                    justify: Justify::Center,
                    ..absolute(x - 30.0, plot.1 + plot.3 + 2.0, 60.0, X_LABELS - 2.0)
                })
                .child(
                    Element::text(
                        NodeKey::formatted(format_args!("{key}-tick-x-{index}-label")),
                        tick_label(*value),
                    )
                    .style(muted.clone()),
                ),
        );
    }
    let mut legend = Vec::new();
    // Every area under every line, so no area covers another series' line.
    let mut lines = Vec::new();
    for (index, line) in series.iter().enumerate() {
        let points: Vec<[f32; 2]> = line
            .points
            .iter()
            .filter(|(x, y)| x.is_finite() && y.is_finite())
            .map(|(x, y)| [to_x(*x), to_y(*y)])
            .collect();
        if line.area
            && let (Some(first), Some(last)) = (points.first(), points.last())
        {
            let mut outline = points.clone();
            outline.extend([[last[0], plot.3], [first[0], plot.3]]);
            children.push(
                Element::polyline(NodeKey::formatted(format_args!("{key}-area-{index}")), outline, 0.0)
                    .named(format!("{} area", line.name))
                    .layout(absolute(plot.0, plot.1, plot.2, plot.3))
                    .style(Style {
                        fill: Some(Token::new(format!("{}/{AREA_OPACITY}", line.color.as_str()))),
                        ..Style::default()
                    }),
            );
        }
        lines.push(
            Element::polyline(
                NodeKey::formatted(format_args!("{key}-series-{index}")),
                points,
                LINE_WIDTH,
            )
            .named(line.name.clone())
            .layout(absolute(plot.0, plot.1, plot.2, plot.3))
            .style(Style {
                foreground: Some(line.color.clone()),
                ..Style::default()
            }),
        );
        legend.push(
            Element::container(NodeKey::formatted(format_args!("{key}-legend-{index}")))
                .layout(LayoutStyle {
                    gap: cx.space(Space::Xs),
                    align_items: Align::Center,
                    ..LayoutStyle::default()
                })
                .child(
                    Element::polyline(
                        NodeKey::formatted(format_args!("{key}-legend-{index}-mark")),
                        vec![[0.0, 5.0], [14.0, 5.0]],
                        3.0,
                    )
                    .style(Style {
                        foreground: Some(line.color.clone()),
                        ..Style::default()
                    }),
                )
                .child(
                    Element::text(
                        NodeKey::formatted(format_args!("{key}-legend-{index}-name")),
                        line.name.clone(),
                    )
                    .style(muted.clone()),
                ),
        );
    }
    children.extend(lines);
    let probe_key = format!("{key}-plot");
    if let Some((px, _)) = cx.pointer_over(&probe_key) {
        let at = x_low + f64::from(px / plot.2) * (x_high - x_low);
        children.extend(readout(
            key,
            series,
            at,
            (plot.0, plot.1, plot.2, plot.3),
            (&to_x, &to_y),
            &muted,
        ));
    }
    // Invisible and on top, so the pointer over the plot is over it: what the readout asks about. Only the pointer
    // reads values, so it is no Tab stop.
    children.push(
        Element::new(probe_key, Role::Group)
            .named(format!("{name} values"))
            .layout(absolute(plot.0, plot.1, plot.2, plot.3))
            .on_event(Handler::Map(Arc::new(|_| None)), EventKind::PointerDown)
            .keeps_focus(),
    );
    children.push(
        Element::container(NodeKey::formatted(format_args!("{key}-legend")))
            .layout(LayoutStyle {
                gap: cx.space(Space::Md),
                align_items: Align::Center,
                ..absolute(plot.0, 0.0, plot.2, LEGEND - 4.0)
            })
            .with_children(legend),
    );
    Element::new(key, Role::Group)
        .named(name)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(children)
}

/// One bar: a category and its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub label: String,
    pub value: f64,
}

impl Bar {
    pub fn new(label: impl Into<String>, value: f64) -> Self {
        Self {
            label: label.into(),
            value,
        }
    }
}

/// Bars from zero up to their values over a grid with round ticks, the value above each bar and its category under
/// it. Every bar is a node with its value as `state.value`, so a test reads the numbers, not the pixels.
pub fn bar_chart<Msg>(
    cx: &ViewCx,
    key: &str,
    name: &str,
    bars: &[Bar],
    color: impl Into<Token>,
    width: f32,
    height: f32,
) -> Element<Msg> {
    let color = color.into();
    let top = bars
        .iter()
        .map(|bar| bar.value)
        .filter(|value| value.is_finite())
        .fold(0.0_f64, f64::max);
    let ticks = nice_ticks(0.0, if top > 0.0 { top } else { 1.0 }, 5);
    let high = ticks.last().copied().unwrap_or(1.0).max(f64::MIN_POSITIVE);
    let plot = (
        Y_LABELS,
        16.0,
        (width - Y_LABELS - 8.0).max(1.0),
        (height - 16.0 - X_LABELS).max(1.0),
    );
    let to_height = |value: f64| ((value.max(0.0) / high) as f32 * plot.3).min(plot.3);
    let muted = Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        typography: Some(token(typography::CAPTION)),
        ..Style::default()
    };
    let mut children = Vec::new();
    for (index, value) in ticks.iter().enumerate() {
        let y = plot.1 + plot.3 - to_height(*value);
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-grid-y-{index}")))
                .layout(absolute(plot.0, y, plot.2, 1.0))
                .style(colored(Some(color::BORDER), None)),
        );
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-tick-y-{index}")))
                .layout(LayoutStyle {
                    justify: Justify::End,
                    align_items: Align::Center,
                    padding: Edges {
                        right: cx.space(Space::Xs),
                        ..Edges::default()
                    },
                    ..absolute(0.0, y - 8.0, Y_LABELS, 16.0)
                })
                .child(
                    Element::text(
                        NodeKey::formatted(format_args!("{key}-tick-y-{index}-label")),
                        tick_label(*value),
                    )
                    .style(muted.clone()),
                ),
        );
    }
    let slot = plot.2 / bars.len().max(1) as f32;
    let bar_width = (slot * 0.6).max(1.0);
    for (index, bar) in bars.iter().enumerate() {
        let value = if bar.value.is_finite() { bar.value } else { 0.0 };
        let bar_height = to_height(value);
        let left = plot.0 + slot * index as f32 + (slot - bar_width) / 2.0;
        let bottom = plot.1 + plot.3;
        children.push(
            Element::new(NodeKey::formatted(format_args!("{key}-bar-{index}")), Role::Group)
                .named(bar.label.clone())
                .state(zelazo_ir::State {
                    value: Some(zelazo_ir::Value::Number(value)),
                    ..zelazo_ir::State::default()
                })
                .layout(absolute(left, bottom - bar_height, bar_width, bar_height))
                .style(Style {
                    fill: Some(color.clone()),
                    radius: Some(token(radius::SM)),
                    ..Style::default()
                }),
        );
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-value-{index}")))
                .layout(LayoutStyle {
                    justify: Justify::Center,
                    ..absolute(plot.0 + slot * index as f32, bottom - bar_height - 16.0, slot, 16.0)
                })
                .child(
                    Element::text(
                        NodeKey::formatted(format_args!("{key}-value-{index}-label")),
                        tick_label(value),
                    )
                    .style(muted.clone()),
                ),
        );
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-category-{index}")))
                .layout(LayoutStyle {
                    justify: Justify::Center,
                    overflow_x: zelazo_ir::Overflow::Clip,
                    ..absolute(plot.0 + slot * index as f32, bottom + 2.0, slot, X_LABELS - 2.0)
                })
                .child(
                    Element::text(
                        NodeKey::formatted(format_args!("{key}-category-{index}-label")),
                        bar.label.clone(),
                    )
                    .style(muted.clone()),
                ),
        );
    }
    Element::new(key, Role::Group)
        .named(name)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(children)
}

type Scale<'a> = (&'a dyn Fn(f64) -> f32, &'a dyn Fn(f64) -> f32);

/// Under the pointer at data `x`: a vertical line, a dot on the nearest point of every series and their values.
fn readout<Msg>(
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
fn short(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_round_and_cover_the_data() {
        assert_eq!(nice_ticks(0.0, 10.0, 5), [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(nice_ticks(3.2, 97.0, 5), [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
        assert_eq!(nice_ticks(-0.3, 0.4, 4), [-0.4, -0.2, 0.0, 0.2, 0.4].map(|v: f64| v));
        assert_eq!(
            nice_ticks(5.0, 5.0, 4),
            [4.0, 4.5, 5.0, 5.5, 6.0],
            "one value gets room around it"
        );
        assert!(nice_ticks(f64::NAN, 1.0, 4).is_empty());
    }

    #[test]
    fn labels_are_short() {
        assert_eq!(tick_label(0.2), "0.2");
        assert_eq!(tick_label(40.0), "40");
        assert_eq!(tick_label(-0.0), "0");
        assert_eq!(tick_label(20_000.0), "20k");
        assert_eq!(tick_label(0.30000000000000004), "0.3");
    }
}
