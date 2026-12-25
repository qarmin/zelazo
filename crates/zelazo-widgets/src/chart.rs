use std::sync::Arc;

pub use pie::{Slice, pie_chart};
use readout::readout;
use scale::{axis_labels, extent, fraction};
pub use scale::{nice_ticks, tick_label};
use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, EventKind, FlexDirection, Justify, LayoutStyle, NodeKey, Position, Role, Size, Style,
    Token,
    tokens::{color, radius, typography},
};

use crate::style::{colored, token};

/// Room left of the plot for the labels of its ticks, more where they are longer.
const Y_LABELS: f32 = 48.0;
/// The width of a character of a label, a little more than most digits have.
const LABEL_CHAR: f32 = 6.5;
const X_LABELS: f32 = 20.0;
/// Between the x axis and its labels, which keeps the first of them off the lowest y label beside it.
const X_GAP: f32 = 2.0;
/// The width of an x label, which is centred on its tick: half of the last one is right of the plot.
const X_LABEL: f32 = 60.0;
const LABEL: f32 = 16.0;
const LEGEND: f32 = 22.0;
const READOUT: f32 = 22.0;
const LINE_WIDTH: f32 = 2.0;
/// Percent of a series color's opacity its area gets.
const AREA_OPACITY: u8 = 22;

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

/// The room the labels round a plot take, for the size of the user's text.
#[derive(Clone, Copy)]
struct Room {
    char: f32,
    /// The height of a label of a tick or a bar.
    label: f32,
    y_labels: f32,
    x_labels: f32,
    x_gap: f32,
    x_label: f32,
    legend: f32,
    /// The height of one line of values under the pointer; more lines, in a narrow plot, make their box taller.
    readout: f32,
}

impl Room {
    fn new(cx: &ViewCx, y_labels: &[String]) -> Self {
        let char = LABEL_CHAR * cx.theme().text_scale.get().max(1.0);
        let longest = y_labels.iter().map(|label| label.chars().count()).max().unwrap_or(0);
        Self {
            char,
            label: cx.beside_text(LABEL),
            y_labels: (longest as f32 * char + 2.0 * cx.space(Space::Xs)).max(Y_LABELS),
            x_labels: cx.beside_text(X_LABELS),
            x_gap: cx.beside_text(X_GAP),
            x_label: cx.beside_text(X_LABEL),
            legend: cx.beside_text(LEGEND),
            readout: cx.beside_text(READOUT),
        }
    }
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
    let points = || {
        series
            .iter()
            .flat_map(|line| &line.points)
            .filter(|(x, y)| x.is_finite() && y.is_finite())
    };
    let (x_min, x_max) = extent(points().map(|point| point.0));
    let (y_min, y_max) = extent(points().map(|point| point.1));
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
    let y_labels = axis_labels(&y_ticks);
    let room = Room::new(cx, &y_labels);
    let plot = (
        room.y_labels,
        room.legend,
        (width - room.y_labels - room.x_label / 2.0).max(1.0),
        (height - room.legend - room.x_labels).max(1.0),
    );
    let to_x = |x: f64| fraction(x, x_low, x_high) as f32 * plot.2;
    let to_y = |y: f64| plot.3 - fraction(y, y_low, y_high) as f32 * plot.3;
    let muted = Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        typography: Some(token(typography::CAPTION)),
        ..Style::default()
    };
    let mut children = Vec::new();
    for (index, (value, text)) in y_ticks.iter().zip(y_labels).enumerate() {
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
                    ..absolute(0.0, y - room.label / 2.0, room.y_labels, room.label)
                })
                .child(
                    Element::text(NodeKey::formatted(format_args!("{key}-tick-y-{index}-label")), text)
                        .style(muted.clone()),
                ),
        );
    }
    for (index, (value, text)) in x_ticks.iter().zip(axis_labels(&x_ticks)).enumerate() {
        let x = plot.0 + to_x(*value);
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-tick-x-{index}")))
                .layout(LayoutStyle {
                    justify: Justify::Center,
                    ..absolute(
                        x - room.x_label / 2.0,
                        plot.1 + plot.3 + room.x_gap,
                        room.x_label,
                        room.x_labels - room.x_gap,
                    )
                })
                .child(
                    Element::text(NodeKey::formatted(format_args!("{key}-tick-x-{index}-label")), text)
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
        let along = f64::from(px / plot.2);
        let at = x_low * (1.0 - along) + x_high * along;
        children.extend(readout(
            key,
            series,
            at,
            (plot.0, plot.1, plot.2, plot.3),
            (&to_x, &to_y),
            (&x_ticks, &y_ticks),
            (&muted, room),
        ));
    }
    // Invisible and on top, so the pointer over the plot is over it: what the readout asks about.
    children.push(
        Element::new(probe_key, Role::Group)
            .named(format!("{name} values"))
            .layout(absolute(plot.0, plot.1, plot.2, plot.3))
            .on_event(Handler::Map(Arc::new(|_| None)), EventKind::Hover),
    );
    children.push(
        Element::container(NodeKey::formatted(format_args!("{key}-legend")))
            .layout(LayoutStyle {
                gap: cx.space(Space::Md),
                align_items: Align::Center,
                ..absolute(plot.0, 0.0, plot.2, room.legend - 4.0)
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

/// Bars from zero to their values (down for one below zero) over a grid with round ticks, the value above each bar and
/// its category under the plot. Every bar is a node with its value as `state.value`, so a test reads the numbers, not the pixels.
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
    let (least, largest) = extent(bars.iter().map(|bar| bar.value).chain([0.0]));
    let ticks = nice_ticks(least, if largest > least { largest } else { 1.0 }, 5);
    let (low, high) = (
        ticks.first().copied().unwrap_or(0.0),
        ticks.last().copied().unwrap_or(1.0),
    );
    let y_labels = axis_labels(&ticks);
    let room = Room::new(cx, &y_labels);
    let plot = (
        room.y_labels,
        room.label,
        (width - room.y_labels - 8.0).max(1.0),
        (height - room.label - room.x_labels).max(1.0),
    );
    let to_y = |value: f64| plot.1 + plot.3 - fraction(value, low, high) as f32 * plot.3;
    let muted = Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        typography: Some(token(typography::CAPTION)),
        ..Style::default()
    };
    let mut children = Vec::new();
    for (index, (value, text)) in ticks.iter().zip(y_labels).enumerate() {
        let y = to_y(*value);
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
                    ..absolute(0.0, y - room.label / 2.0, room.y_labels, room.label)
                })
                .child(
                    Element::text(NodeKey::formatted(format_args!("{key}-tick-y-{index}-label")), text)
                        .style(muted.clone()),
                ),
        );
    }
    let slot = plot.2 / bars.len().max(1) as f32;
    let bar_width = (slot * 0.6).max(1.0);
    for (index, bar) in bars.iter().enumerate() {
        let value = if bar.value.is_finite() { bar.value } else { 0.0 };
        let (top, foot) = (to_y(value.max(0.0)), to_y(value.min(0.0)));
        let left = plot.0 + slot * index as f32 + (slot - bar_width) / 2.0;
        let bottom = plot.1 + plot.3;
        children.push(
            Element::new(NodeKey::formatted(format_args!("{key}-bar-{index}")), Role::Group)
                .named(bar.label.clone())
                .state(zelazo_ir::State {
                    value: Some(zelazo_ir::Value::Number(value)),
                    ..zelazo_ir::State::default()
                })
                .layout(absolute(left, top, bar_width, foot - top))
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
                    ..absolute(plot.0 + slot * index as f32, top - room.label, slot, room.label)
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
                    ..absolute(
                        plot.0 + slot * index as f32,
                        bottom + room.x_gap,
                        slot,
                        room.x_labels - room.x_gap,
                    )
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

mod pie;
mod readout;
mod scale;
