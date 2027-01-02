use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, EventKind, FlexDirection, Justify, LayoutStyle, NodeKey, Role, Size, Style, Token,
    tokens::{color, typography},
};

use super::{
    AREA_OPACITY, LINE_WIDTH, Room, Series, absolute, nice_ticks,
    readout::readout,
    scale::{axis_labels, byte_unit, extent, fraction, reading},
};
use crate::style::{colored, token};

/// Between the last line of the legend and the plot, and between two lines.
const LEGEND_GAP: f32 = 4.0;
/// How long the piece of line before a name is.
const LEGEND_MARK: f32 = 14.0;
const LEGEND_STROKE: f32 = 3.0;

type Text<'a> = Box<dyn Fn(f64) -> String + 'a>;

/// Lines over a grid, see [`line_chart`].
pub struct LineChart<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: &'a str,
    series: &'a [Series],
    width: f32,
    height: f32,
    x_covers: Option<(f64, f64)>,
    y_covers: Option<(f64, f64)>,
    x_text: Option<Text<'a>>,
    y_text: Option<Text<'a>>,
    y_bytes: Option<&'a str>,
}

/// Lines over a grid with round ticks on both axes and a legend; every series is a polyline node, so the tree holds
/// the drawn points and a test or an agent can read them. The axes begin and end where the data does, unless
/// [`LineChart::x_covers`] and [`LineChart::y_covers`] say more.
pub fn line_chart<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: &'a str,
    series: &'a [Series],
    width: f32,
    height: f32,
) -> LineChart<'a> {
    LineChart {
        cx,
        key,
        name,
        series,
        width,
        height,
        x_covers: None,
        y_covers: None,
        x_text: None,
        y_text: None,
        y_bytes: None,
    }
}

fn covered(range: Option<(f64, f64)>) -> impl Iterator<Item = f64> {
    range.into_iter().flat_map(<[f64; 2]>::from)
}

fn labels(ticks: &[f64], text: Option<&(dyn Fn(f64) -> String + '_)>) -> Vec<String> {
    text.map_or_else(
        || axis_labels(ticks),
        |text| ticks.iter().map(|value| text(*value)).collect(),
    )
}

/// How many names of the legend stand on each of its lines: as many as fit into `width`, one at least.
fn legend_lines(cx: &ViewCx, series: &[Series], room: Room, width: f32) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut taken = f32::INFINITY;
    for line in series {
        let text = cx
            .text_width(&line.name, typography::CAPTION)
            .unwrap_or_else(|| line.name.chars().count() as f32 * room.char);
        let entry = LEGEND_MARK + LEGEND_STROKE + cx.space(Space::Xs) + text.ceil();
        let beside = taken + cx.space(Space::Md) + entry;
        match lines.last_mut() {
            Some(names) if beside <= width => {
                *names += 1;
                taken = beside;
            }
            _ => {
                lines.push(1);
                taken = entry;
            }
        }
    }
    lines
}

/// Which ticks of an axis `width` long get a label when each label takes `label`: all, or those at a multiple of a
/// larger step, so that zero keeps its own.
fn labelled(ticks: &[f64], width: f32, label: f32) -> impl Fn(usize) -> bool {
    let steps = ticks.len().saturating_sub(1).max(1);
    let every = ((label * steps as f32 / width).ceil() as usize).max(1);
    let step = match ticks {
        [first, second, ..] => second - first,
        _ => 1.0,
    };
    // Counted from the tick nearest to zero, or the first where the axis does not reach it.
    let from = ticks
        .iter()
        .position(|tick| tick.abs() < step / 2.0)
        .unwrap_or_default();
    move |index| index.abs_diff(from).is_multiple_of(every)
}

impl<'a> LineChart<'a> {
    /// The x axis shows at least `low..=high`: the last minute, though the first readings only came in now.
    #[must_use]
    pub fn x_covers(mut self, low: f64, high: f64) -> Self {
        self.x_covers = Some((low, high));
        self
    }

    /// The y axis shows at least `low..=high`: percent from 0 to 100, so that a live chart keeps its scale instead of
    /// following every reading.
    #[must_use]
    pub fn y_covers(mut self, low: f64, high: f64) -> Self {
        self.y_covers = Some((low, high));
        self
    }

    /// What stands for a value under the x axis and in the readout, `30 s` for -30.
    #[must_use]
    pub fn x_text(mut self, text: impl Fn(f64) -> String + 'a) -> Self {
        self.x_text = Some(Box::new(text));
        self
    }

    /// What stands for a value beside the y axis and in the readout, `1.5 MiB/s`.
    #[must_use]
    pub fn y_text(mut self, text: impl Fn(f64) -> String + 'a) -> Self {
        self.y_text = Some(Box::new(text));
        self
    }

    /// The values are bytes: ticks round in the binary unit that fits the largest, `20 MiB`, with `after` behind it (`/s`
    /// for a speed). [`Self::y_text`] has the last word on the labels.
    #[must_use]
    pub fn y_in_bytes(mut self, after: &'a str) -> Self {
        self.y_bytes = Some(after);
        self
    }

    pub fn build<Msg>(self) -> Element<Msg> {
        let Self {
            cx,
            key,
            name,
            series,
            width,
            height,
            ..
        } = self;
        let points = || {
            series
                .iter()
                .flat_map(|line| &line.points)
                .filter(|(x, y)| x.is_finite() && y.is_finite())
        };
        let (x_min, x_max) = extent(points().map(|point| point.0).chain(covered(self.x_covers)));
        let (y_min, y_max) = extent(points().map(|point| point.1).chain(covered(self.y_covers)));
        let x_ticks = nice_ticks(x_min, x_max, 6);
        let (unit, unit_name) = self
            .y_bytes
            .map_or((1.0, ""), |_| byte_unit(y_min.abs().max(y_max.abs())));
        let in_unit = nice_ticks(y_min / unit, y_max / unit, 5);
        let y_ticks: Vec<f64> = in_unit.iter().map(|tick| tick * unit).collect();
        let (x_low, x_high) = (
            x_ticks.first().copied().unwrap_or(0.0),
            x_ticks.last().copied().unwrap_or(1.0),
        );
        let (y_low, y_high) = (
            y_ticks.first().copied().unwrap_or(0.0),
            y_ticks.last().copied().unwrap_or(1.0),
        );
        let y_labels = match (&self.y_text, self.y_bytes) {
            (None, Some(after)) => {
                let numbers = axis_labels(&in_unit);
                numbers
                    .iter()
                    .map(|number| format!("{number} {unit_name}{after}"))
                    .collect()
            }
            (text, _) => labels(&y_ticks, text.as_deref()),
        };
        let x_labels = labels(&x_ticks, self.x_text.as_deref());
        let room = Room::new(cx, &y_labels, &x_labels);
        let plot_width = (width - room.y_labels - room.x_label / 2.0).max(1.0);
        let legend_lines = legend_lines(cx, series, room, plot_width);
        let legend_height = room.legend * legend_lines.len().max(1) as f32;
        let plot = (
            room.y_labels,
            legend_height,
            plot_width,
            (height - legend_height - room.x_labels).max(1.0),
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
        let shown = labelled(&x_ticks, plot.2, room.x_step);
        for (index, (value, text)) in x_ticks.iter().zip(x_labels).enumerate() {
            if !shown(index) {
                continue;
            }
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
                            vec![[0.0, 5.0], [LEGEND_MARK, 5.0]],
                            LEGEND_STROKE,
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
                        .style(muted.clone())
                        .ellipsis(),
                    ),
            );
        }
        children.extend(lines);
        let probe_key = format!("{key}-plot");
        if let Some((px, _)) = cx.pointer_over(&probe_key) {
            let along = f64::from(px / plot.2);
            let read_x = |value: f64| {
                self.x_text
                    .as_ref()
                    .map_or_else(|| reading(value, &x_ticks), |text| text(value))
            };
            let read_y = |value: f64| match (&self.y_text, self.y_bytes) {
                (Some(text), _) => text(value),
                (None, Some(after)) => format!("{} {unit_name}{after}", reading(value / unit, &in_unit)),
                (None, None) => reading(value, &y_ticks),
            };
            let at = x_low * (1.0 - along) + x_high * along;
            children.extend(readout(
                key,
                series,
                at,
                (plot.0, plot.1, plot.2, plot.3),
                (&to_x, &to_y),
                (&read_x, &read_y),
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
                .layout(absolute(plot.0, 0.0, plot.2, legend_height - LEGEND_GAP))
                .with_children(legend_lines.into_iter().enumerate().map(|(line, names)| {
                    Element::container(NodeKey::formatted(format_args!("{key}-legend-line-{line}")))
                        .layout(LayoutStyle {
                            gap: cx.space(Space::Md),
                            align_items: Align::Center,
                            ..absolute(0.0, room.legend * line as f32, plot.2, room.legend - LEGEND_GAP)
                        })
                        .with_children(legend.drain(..names))
                })),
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
}
