//! What every slider shares: the values along its track, where they lie on it, and the pieces it is drawn from.

use std::ops::RangeInclusive;

use zelazo_app::{Element, Key};
use zelazo_ir::{
    Dimension, Edges, LayoutStyle, Limits, NodeKey, PanAxis, Position, Size, Style,
    tokens::{color, radius},
};

use crate::{
    number::{decimals_of, round_to},
    style::boxed,
};

/// The box of a slider across its track.
pub const SLIDER_HEIGHT: f32 = 24.0;
pub(crate) const THUMB: f32 = 16.0;
pub(crate) const TRACK: f32 = 4.0;
/// How much narrower than high a [`ThumbShape::Bar`] is.
const BAR_RATIO: f32 = 0.4;
/// A key moves a slider without steps, or with a logarithmic scale, by this part of its track.
const KEY_FRACTION: f64 = 0.01;
const PAGE_KEYS: f64 = 10.0;
/// How many roundings a step counted from the start can be off by.
const ROUNDING_ERRORS: f64 = 4.0;
/// How far from a whole number of steps, in steps, a value may be and still stand on one.
const ON_STEP: f64 = 1e-6;
const TICK_LENGTH: f32 = 10.0;
const TICK_WIDTH: f32 = 1.0;
/// Ticks closer together than this would be a gray bar, so none are drawn.
const LEAST_TICK_GAP: f32 = 4.0;

/// How a slider spreads its values along the track.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SliderScale {
    #[default]
    Linear,
    /// Every decade takes the same room. A range that holds 0 has no first decade: values under `smallest` in size
    /// are spread evenly there, and the ones above and below it by decades, negative ones too.
    Logarithmic { smallest: f64 },
}

impl SliderScale {
    /// A growing function of `value` whose results are spread evenly along the track.
    fn place(self, value: f64, min: f64, max: f64) -> f64 {
        match self {
            Self::Linear => value,
            Self::Logarithmic { .. } if min > 0.0 => value.max(min).ln(),
            Self::Logarithmic { .. } if max < 0.0 => -(-value.min(max)).ln(),
            Self::Logarithmic { smallest } => (value / positive(smallest)).asinh(),
        }
    }

    /// The value [`Self::place`] put at `place`.
    fn value(self, place: f64, min: f64, max: f64) -> f64 {
        match self {
            Self::Linear => place,
            Self::Logarithmic { .. } if min > 0.0 => place.exp(),
            Self::Logarithmic { .. } if max < 0.0 => -(-place).exp(),
            Self::Logarithmic { smallest } => place.sinh() * positive(smallest),
        }
    }
}

fn positive(smallest: f64) -> f64 {
    if smallest.is_finite() && smallest > 0.0 {
        smallest
    } else {
        1.0
    }
}

/// The values a slider moves between: steps of `step` from the start of the range and the end of it, which may lie
/// between two steps. A step of 0 takes every value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub scale: SliderScale,
}

impl Steps {
    /// Steps of 1 over `range`. One without a finite end, such as the least and the greatest of no data, holds a single
    /// value: there is no track to spread it on.
    pub fn over(range: &RangeInclusive<f64>) -> Self {
        let (min, max) = (*range.start(), *range.end());
        let (min, max) = match (min.is_finite(), max.is_finite()) {
            (true, true) => (min, max),
            (true, false) => (min, min),
            (false, true) => (max, max),
            (false, false) => (0.0, 0.0),
        };
        Self {
            min,
            max,
            step: 1.0,
            scale: SliderScale::Linear,
        }
    }

    /// What is no length of a step takes every value, as 0 does.
    pub fn by(self, step: f64) -> Self {
        Self {
            step: if step.is_finite() { step } else { 0.0 },
            ..self
        }
    }

    pub fn snap(self, value: f64) -> f64 {
        if !value.is_finite() {
            return self.min;
        }
        let end = self.max.max(self.min);
        let value = value.clamp(self.min, end);
        let snapped = if self.step > 0.0 {
            self.on_step(((value - self.min) / self.step).round())
        } else {
            value
        };
        if snapped > end || end - value < (snapped - value).abs() {
            end
        } else {
            snapped
        }
    }

    /// `count` steps from `value`; the end of the range is a step from the last one before it.
    fn stepped(self, value: f64, count: f64) -> f64 {
        let from = self.whole_steps(value, if count > 0.0 { f64::floor } else { f64::ceil });
        self.on_step(from + count).clamp(self.min, self.max.max(self.min))
    }

    /// How many steps `value` is from the start, `round`ed when it lies between two.
    fn whole_steps(self, value: f64, round: fn(f64) -> f64) -> f64 {
        let place = (value - self.min) / self.step;
        let nearest = place.round();
        if (place - nearest).abs() < ON_STEP {
            nearest
        } else {
            round(place)
        }
    }

    /// The step at `value` or the first one after it.
    pub fn at_least(self, value: f64) -> f64 {
        self.beside(value, f64::ceil)
    }

    /// The step at `value` or the last one before it.
    pub fn at_most(self, value: f64) -> f64 {
        self.beside(value, f64::floor)
    }

    fn beside(self, value: f64, round: fn(f64) -> f64) -> f64 {
        let end = self.max.max(self.min);
        if self.step <= 0.0 || value >= end {
            return value.clamp(self.min, end);
        }
        self.on_step(self.whole_steps(value, round)).clamp(self.min, end)
    }

    /// The value `count` steps from the start, without the error of the last digit that adding fractions brings
    /// (0.30000000000000004).
    fn on_step(self, count: f64) -> f64 {
        let way = count * self.step;
        let value = self.min + way;
        if self.step.fract() == 0.0 && self.min.fract() == 0.0 {
            return value;
        }
        let written = round_to(value, decimals_of(self.min).max(decimals_of(self.step)));
        let error = ROUNDING_ERRORS * f64::EPSILON * (self.min.abs() + way.abs());
        if (written - value).abs() <= error {
            written
        } else {
            value
        }
    }

    pub fn limits(self) -> Limits {
        Limits::new(self.min, self.max.max(self.min), self.step)
    }

    /// Where `value` sits along the track, 0 to 1.
    pub fn fraction(self, value: f64) -> f64 {
        let place = |value: f64| self.scale.place(value, self.min, self.max);
        let span = place(self.max) - place(self.min);
        if span > 0.0 {
            ((place(value) - place(self.min)) / span).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The value at `fraction` of the track, on a step.
    pub fn value_at(self, fraction: f64) -> f64 {
        if fraction <= 0.0 {
            return self.snap(self.min);
        }
        if fraction >= 1.0 {
            return self.snap(self.max);
        }
        let place = |value: f64| self.scale.place(value, self.min, self.max);
        let (start, end) = (place(self.min), place(self.max));
        self.snap(self.scale.value(start + fraction * (end - start), self.min, self.max))
    }

    /// The new value for a key, or `None` for keys a slider leaves alone.
    pub fn key(self, key: Key, value: f64) -> Option<f64> {
        Some(match key {
            Key::Left | Key::Down => self.moved(value, -1.0),
            Key::Right | Key::Up => self.moved(value, 1.0),
            Key::PageDown => self.moved(value, -PAGE_KEYS),
            Key::PageUp => self.moved(value, PAGE_KEYS),
            Key::Home => self.snap(self.min),
            Key::End => self.snap(self.max),
            _ => return None,
        })
    }

    /// `value` after `count` key steps: a step each, or a hundredth of the track where a step says little (a
    /// logarithmic scale, no steps at all), which is at least one step.
    fn moved(self, value: f64, count: f64) -> f64 {
        let by_steps = if self.step > 0.0 {
            self.stepped(value, count)
        } else {
            value
        };
        if self.step > 0.0 && self.scale == SliderScale::Linear {
            return by_steps;
        }
        let along = self.value_at(self.fraction(value) + count * KEY_FRACTION);
        if (along - value).abs() >= (by_steps - value).abs() {
            along
        } else {
            by_steps
        }
    }
}

/// How a thumb is drawn; the pointer finds the slider all along its track either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThumbShape {
    #[default]
    Circle,
    /// A rounded bar across the track.
    Bar,
}

/// The track of a slider: how long it is, which way it goes and how large the thumb on it is. Places are counted from
/// the start of the range, which is the left end (the right one with `from_right`), or the bottom of a vertical track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Track {
    pub length: f32,
    pub thumb: f32,
    pub thickness: f32,
    pub vertical: bool,
    /// Of a track that lies: it runs from the right, as the text around it does.
    pub from_right: bool,
    pub shape: ThumbShape,
}

impl Track {
    pub fn axis(&self) -> PanAxis {
        if self.vertical {
            PanAxis::Vertical
        } else {
            PanAxis::Horizontal
        }
    }

    /// How far the middle of the thumb goes.
    fn travel(&self) -> f32 {
        (self.length - self.thumb).max(1.0)
    }

    /// How much of the way of the thumb the thumb itself covers.
    pub fn thumb_fraction(&self) -> f64 {
        f64::from(self.thumb / self.travel())
    }

    /// The middle of a thumb at `fraction`.
    pub fn center(&self, fraction: f64) -> f32 {
        self.thumb / 2.0 + fraction as f32 * self.travel()
    }

    /// The part of the track under the pointer at `x`, `y` in the slider's box.
    pub fn fraction_at(&self, x: f32, y: f32) -> f64 {
        let along = match (self.vertical, self.from_right) {
            (true, _) => self.length - y,
            (false, true) => self.length - x,
            (false, false) => x,
        };
        f64::from((along - self.thumb / 2.0) / self.travel())
    }

    /// The part of the track `way` goes along it, below 0 towards the start.
    pub fn fraction_of(&self, (x, y): (f32, f32)) -> f64 {
        self.fraction_at(x, y) - self.fraction_at(0.0, 0.0)
    }

    pub fn size(&self) -> Size<Dimension> {
        self.sides(self.length, SLIDER_HEIGHT)
    }

    fn sides(&self, along: f32, across: f32) -> Size<Dimension> {
        let (width, height) = if self.vertical {
            (across, along)
        } else {
            (along, across)
        };
        Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        }
    }

    /// A piece `length` long from `start`, `thickness` across, in the middle of the box.
    fn piece<Msg>(&self, key: NodeKey, start: f32, length: f32, thickness: f32) -> Element<Msg> {
        let side = (SLIDER_HEIGHT - thickness) / 2.0;
        let from_end = self.length - start - length;
        let (top, left) = match (self.vertical, self.from_right) {
            (true, _) => (from_end, side),
            (false, true) => (side, from_end),
            (false, false) => (side, start),
        };
        Element::container(key).layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(top),
                left: Some(left),
                right: None,
                bottom: None,
            },
            size: self.sides(length, thickness),
            ..LayoutStyle::default()
        })
    }

    /// The track itself, from one place to the other.
    pub fn line<Msg>(&self, key: NodeKey, ends: (f32, f32), color: &'static str) -> Element<Msg> {
        self.stretch(key, ends, boxed(color, None, radius::FULL))
    }

    /// The part of the track in the fill color, from one place to the other; it lights up with the slider.
    pub fn fill<Msg>(&self, key: NodeKey, ends: (f32, f32), color: &'static str) -> Element<Msg> {
        self.stretch(key, ends, boxed(color, None, radius::FULL).part())
    }

    fn stretch<Msg>(&self, key: NodeKey, (start, end): (f32, f32), style: Style) -> Element<Msg> {
        self.piece(key, start, (end - start).max(0.0), self.thickness)
            .style(style)
    }

    /// It lights up with the slider, or with the thumb it is drawn in.
    pub fn thumb<Msg>(&self, key: NodeKey, fraction: f64, color: &'static str) -> Element<Msg> {
        let along = match self.shape {
            ThumbShape::Circle => self.thumb,
            ThumbShape::Bar => self.thumb * BAR_RATIO,
        };
        self.piece(key, self.center(fraction) - along / 2.0, along, self.thumb)
            .style(boxed(color, None, radius::FULL).part())
    }

    /// A line across the track at every multiple of `every` from the start of the range.
    pub fn ticks<Msg>(&self, key: &str, steps: Steps, every: f64) -> Vec<Element<Msg>> {
        let count = ((steps.max - steps.min) / every).floor();
        let most = self.travel() / LEAST_TICK_GAP;
        if !(every > 0.0 && count.is_finite() && count >= 0.0 && count <= f64::from(most)) {
            return Vec::new();
        }
        (0..=count as usize)
            .map(|index| {
                let center = self.center(steps.fraction(steps.min + index as f64 * every));
                self.piece(
                    NodeKey::formatted(format_args!("{key}-tick-{index}")),
                    center - TICK_WIDTH / 2.0,
                    TICK_WIDTH,
                    TICK_LENGTH,
                )
                .style(boxed(color::ON_SURFACE_MUTED, None, radius::FULL))
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "slider_track_tests.rs"]
mod tests;
