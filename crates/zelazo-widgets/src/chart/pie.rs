//! Shares of a whole as slices of a circle, or of a ring with what is under the pointer named in its middle.

use std::{f32::consts::TAU, ops::Range, sync::Arc};

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, Edges, EventKind, FlexDirection, Justify, LayoutStyle, NodeKey, Role, State, Style, Token, Value,
    tokens::{color, radius, typography},
};

use super::{absolute, tick_label};
use crate::style::{boxed, colored, token};

/// The longest straight piece of an arc: shorter ones could not be told from a curve.
const ARC_STEP: f32 = 3.0;
/// Between two slices.
const SLICE_GAP: f32 = 1.5;
/// How far the slice under the pointer moves out.
const LIFT: f32 = 4.0;
/// Part of the radius: a smaller hole has no room for a text.
const LEAST_HOLE_WITH_TEXT: f32 = 0.5;
const LEGEND_MARK: f32 = 10.0;
/// Where the first slice starts: at the top.
const TOP: f32 = -0.25;

/// A part of a whole, drawn in `color` (a theme token or a literal such as `#00e5ff`).
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub label: String,
    pub value: f64,
    pub color: Token,
}

impl Slice {
    pub fn new(label: impl Into<String>, value: f64, color: impl Into<Token>) -> Self {
        Self {
            label: label.into(),
            value,
            color: color.into(),
        }
    }

    /// What cannot be a part of a whole takes no room.
    fn part(&self) -> f64 {
        if self.value.is_finite() {
            self.value.max(0.0)
        } else {
            0.0
        }
    }
}

/// A circle of the diameter `size` cut into `slices` clockwise from the top, beside a legend with their values and
/// percents, or over it where there is no room. `hole` is the part of the radius left empty in the middle: 0 is a pie, 0.6 a ring, whose middle shows the
/// sum or the slice under the pointer. Every slice is a node `<key>-slice-<index>` with its value as `state.value`.
pub fn pie_chart<Msg>(cx: &ViewCx, key: &str, name: &str, slices: &[Slice], size: f32, hole: f32) -> Element<Msg> {
    let pie = Pie {
        cx,
        key,
        slices,
        turns: turns(slices),
        size,
        hole: hole.clamp(0.0, 0.95),
    };
    let probe = NodeKey::joined(key, "-probe");
    let hovered = cx.pointed_part(probe.as_str(), pie.slice_finder());
    let circle = Element::container(NodeKey::joined(key, "-circle"))
        .layout(LayoutStyle {
            size: zelazo_ir::Size {
                width: zelazo_ir::Dimension::Px(size),
                height: zelazo_ir::Dimension::Px(size),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(
            slices
                .iter()
                .enumerate()
                .filter_map(|(index, _)| pie.slice(index, hovered)),
        )
        .with_children((pie.hole >= LEAST_HOLE_WITH_TEXT).then(|| pie.middle(hovered)))
        // On top of the slices and only for the pointer, which it is asked about.
        .child(
            Element::new(probe, Role::Group)
                .named(format!("{name} values"))
                .layout(absolute(0.0, 0.0, size, size))
                .on_event(Handler::Map(Arc::new(|_| None)), EventKind::Hover)
                .keeps_focus(),
        );
    let legend = Element::container(NodeKey::joined(key, "-legend"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        })
        .with_children((0..slices.len()).filter_map(|index| pie.legend_row(index, hovered)));
    Element::new(key, Role::Group)
        .named(name)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            gap: cx.space(Space::Lg),
            align_items: Align::Center,
            shrink: 0.0,
            wrap: true,
            max_size: zelazo_ir::Size {
                width: zelazo_ir::Dimension::Percent(100.0),
                height: zelazo_ir::Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .child(circle)
        .child(legend)
}

struct Pie<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    slices: &'a [Slice],
    /// Where each slice starts and ends, in turns from the top.
    turns: Vec<Range<f32>>,
    size: f32,
    hole: f32,
}

fn turns(slices: &[Slice]) -> Vec<Range<f32>> {
    let sum: f64 = slices.iter().map(Slice::part).sum();
    let whole = if sum > 0.0 { sum } else { 1.0 };
    slices
        .iter()
        .scan(0.0, |start, slice| {
            let from = *start;
            *start += slice.part() / whole;
            Some(from as f32..*start as f32)
        })
        .collect()
}

impl Pie<'_> {
    fn part(&self, name: &str, index: usize) -> NodeKey {
        NodeKey::formatted(format_args!("{}-{name}-{index}", self.key))
    }

    /// Room for a slice to move out in.
    fn radius(&self) -> f32 {
        (self.size / 2.0 - LIFT).max(1.0)
    }

    /// Tells the slice a point of the circle's box is on.
    fn slice_finder(&self) -> impl Fn(f32, f32) -> Option<usize> + Send + Sync + use<> {
        let (turns, middle, radius) = (self.turns.clone(), self.size / 2.0, self.radius());
        let ring = radius * self.hole..=radius;
        move |x, y| {
            let (dx, dy) = (x - middle, y - middle);
            if !ring.contains(&dx.hypot(dy)) {
                return None;
            }
            let turn = (dy.atan2(dx) / TAU - TOP).rem_euclid(1.0);
            turns.iter().position(|turns| turns.contains(&turn))
        }
    }

    fn slice<Msg>(&self, index: usize, hovered: Option<usize>) -> Option<Element<Msg>> {
        let (slice, turns) = (self.slices.get(index)?, self.turns.get(index)?);
        if turns.is_empty() {
            return None;
        }
        let lift = if hovered == Some(index) { LIFT } else { 0.0 };
        let points = outline(turns, self.size / 2.0, self.radius(), self.hole, lift);
        Some(
            Element::polyline(self.part("slice", index), points, 0.0)
                .named(slice.label.clone())
                .state(State {
                    value: Some(Value::Number(slice.part())),
                    ..State::default()
                })
                .layout(absolute(0.0, 0.0, self.size, self.size))
                .style(Style {
                    fill: Some(slice.color.clone()),
                    ..Style::default()
                }),
        )
    }

    fn percent(&self, index: usize) -> String {
        let share = self.turns.get(index).map_or(0.0, |turns| turns.end - turns.start);
        format!("{:.1}%", share * 100.0)
    }

    fn middle<Msg>(&self, hovered: Option<usize>) -> Element<Msg> {
        let (value, caption) = match hovered.and_then(|index| Some((index, self.slices.get(index)?))) {
            Some((index, slice)) => (self.percent(index), slice.label.clone()),
            None => (tick_label(self.slices.iter().map(Slice::part).sum()), String::new()),
        };
        let inner = 2.0 * self.radius() * self.hole;
        let side = (self.size - inner) / 2.0;
        let mut large = colored(None, Some(color::ON_SURFACE));
        large.typography = Some(token(typography::TITLE));
        let caption = (!caption.is_empty()).then(|| {
            Element::text(NodeKey::joined(self.key, "-middle-label"), caption)
                .style(muted())
                .ellipsis()
        });
        Element::container(NodeKey::joined(self.key, "-middle"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                align_items: Align::Center,
                justify: Justify::Center,
                padding: Edges::symmetric(0.0, inner * 0.1),
                ..absolute(side, side, inner, inner)
            })
            .child(Element::text(NodeKey::joined(self.key, "-middle-value"), value).style(large))
            .with_children(caption)
    }

    fn legend_row<Msg>(&self, index: usize, hovered: Option<usize>) -> Option<Element<Msg>> {
        let slice = self.slices.get(index)?;
        let style = if hovered == Some(index) {
            boxed(color::SURFACE_VARIANT, None, radius::SM)
        } else {
            Style::default()
        };
        let mark = Element::container(self.part("legend-mark", index))
            .layout(LayoutStyle {
                size: zelazo_ir::Size {
                    width: zelazo_ir::Dimension::Px(LEGEND_MARK),
                    height: zelazo_ir::Dimension::Px(LEGEND_MARK),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(slice.color.clone()),
                radius: Some(token(radius::SM)),
                ..Style::default()
            });
        let numbers = format!("{} ({})", tick_label(slice.value), self.percent(index));
        Some(
            Element::container(self.part("legend", index))
                .layout(LayoutStyle {
                    direction: self.cx.row_direction(),
                    gap: self.cx.space(Space::Sm),
                    align_items: Align::Center,
                    padding: Edges::symmetric(3.0, self.cx.space(Space::Sm)),
                    ..LayoutStyle::default()
                })
                .style(style)
                .child(mark)
                .child(Element::text(self.part("legend-name", index), slice.label.clone()))
                .child(Element::container(self.part("legend-space", index)).grow())
                .child(Element::text(self.part("legend-value", index), numbers).style(muted())),
        )
    }
}

fn muted() -> Style {
    let mut style = colored(None, Some(color::ON_SURFACE_MUTED));
    style.typography = Some(token(typography::CAPTION));
    style
}

/// The outline of a slice in a box of twice `center`: along the outer arc and back along the inner one, or to the middle.
fn outline(turns: &Range<f32>, center: f32, radius: f32, hole: f32, lift: f32) -> Vec<[f32; 2]> {
    let middle = (f32::midpoint(turns.start, turns.end) + TOP) * TAU;
    let whole = turns.end - turns.start >= 1.0 - f32::EPSILON;
    let lift = if whole { 0.0 } else { lift };
    let (x, y) = (center + lift * middle.cos(), center + lift * middle.sin());
    let arc = |radius: f32| -> Vec<[f32; 2]> {
        // The gap is as wide at the inner arc as at the outer one, and never eats up a thin slice.
        let gap = if whole {
            0.0
        } else {
            (SLICE_GAP / (TAU * radius.max(SLICE_GAP))).min((turns.end - turns.start) / 2.0)
        };
        let (from, to) = (turns.start + gap / 2.0 + TOP, turns.end - gap / 2.0 + TOP);
        let steps = ((to - from) * TAU * radius / ARC_STEP).ceil().max(1.0);
        (0..=steps as usize)
            .map(|step| {
                let angle = (from + (to - from) * step as f32 / steps) * TAU;
                [x + radius * angle.cos(), y + radius * angle.sin()]
            })
            .collect()
    };
    let mut points = arc(radius);
    if hole > 0.0 {
        points.extend(arc(radius * hole).into_iter().rev());
    } else if !whole {
        points.push([x, y]);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slices(values: &[f64]) -> Vec<Slice> {
        values
            .iter()
            .map(|value| Slice::new("part", *value, "#ff0000"))
            .collect()
    }

    fn pie<'a>(cx: &'a ViewCx, slices: &'a [Slice], hole: f32) -> Pie<'a> {
        Pie {
            cx,
            key: "pie",
            slices,
            turns: turns(slices),
            size: 200.0,
            hole,
        }
    }

    #[test]
    fn slices_share_one_turn_and_what_is_no_part_takes_none() {
        assert_eq!(turns(&slices(&[1.0, 2.0, 1.0])), [0.0..0.25, 0.25..0.75, 0.75..1.0]);
        assert_eq!(turns(&slices(&[-3.0, 1.0, f64::NAN])), [0.0..0.0, 0.0..1.0, 1.0..1.0]);
        assert_eq!(turns(&slices(&[0.0])).first(), Some(&(0.0..0.0)));
    }

    #[test]
    fn the_pointer_finds_the_slice_clockwise_from_the_top() {
        let (cx, slices) = (ViewCx::default(), slices(&[1.0, 1.0, 1.0, 1.0]));
        let pie = pie(&cx, &slices, 0.5);
        let at = pie.slice_finder();
        assert_eq!((at(170.0, 40.0), at(170.0, 160.0)), (Some(0), Some(1)));
        assert_eq!((at(30.0, 160.0), at(30.0, 40.0)), (Some(2), Some(3)));
        assert_eq!(
            (at(100.0, 100.0), at(2.0, 2.0)),
            (None, None),
            "the hole and the corner"
        );
    }

    #[test]
    fn an_outline_stays_in_its_quarter_and_its_circle() {
        for hole in [0.0, 0.6] {
            let points = outline(&(0.0..0.25), 100.0, 96.0, hole, 0.0);
            assert!(points.iter().all(|[x, y]| *x >= 99.9 && *y <= 100.1), "{points:?}");
            let longest = points
                .iter()
                .map(|[x, y]| (x - 100.0).hypot(y - 100.0))
                .fold(0.0, f32::max);
            assert!((95.9..96.1).contains(&longest), "{longest}");
        }
        let thin = outline(&(0.5..0.5001), 100.0, 96.0, 0.0, 0.0);
        assert!(thin.len() >= 3, "{thin:?}");
    }
}
