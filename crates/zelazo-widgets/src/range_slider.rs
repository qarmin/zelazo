//! A stretch of a range picked with two thumbs on one track, as egui's `RangeSlider` and Qt Quick's.

use std::{cmp::Ordering, ops::RangeInclusive, sync::Arc};

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{Extent, LayoutStyle, Limits, NodeKey, Role, State, Value, WritingDirection, tokens::color};

use crate::{
    slider::DEFAULT_LENGTH,
    slider_track::{SliderScale, Steps, THUMB, TRACK, ThumbShape, Track},
};

/// One of the two thumbs of a [`range_slider`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeEnd {
    Low,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RangeInput {
    /// The button went down on the track: the nearer thumb follows the pointer now.
    Press {
        end: RangeEnd,
        /// Under the pointer, or where the thumb was when the press is on it.
        value: f64,
        /// How far from the middle of the thumb the pointer took it, as a part of the track.
        beside: f64,
    },
    /// A drag or a key moved a thumb there; it is inside the range and does not pass the other one.
    Move(RangeEnd, f64),
    Release,
    /// A drag was taken back: both values are what they were when the button went down.
    Cancel,
}

/// The two values of a [`range_slider`] and which thumb the pointer holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RangeState {
    pub low: f64,
    pub high: f64,
    held: Option<Held>,
    /// Both values when the button went down last.
    before: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    end: RangeEnd,
    beside: f64,
}

impl RangeState {
    pub fn new(low: f64, high: f64) -> Self {
        Self {
            low,
            high: high.max(low),
            held: None,
            before: None,
        }
    }

    /// Whether the pointer holds a thumb now: work that takes long can wait for the release.
    pub fn is_dragging(&self) -> bool {
        self.held.is_some()
    }

    /// Takes an input; returns both values when one of them changed.
    pub fn apply(&mut self, input: RangeInput) -> Option<(f64, f64)> {
        let (end, value) = match input {
            RangeInput::Press { end, value, beside } => {
                if self.held.is_none() {
                    self.before = Some((self.low, self.high));
                }
                self.held = Some(Held { end, beside });
                (end, value)
            }
            RangeInput::Move(end, value) => (end, value),
            RangeInput::Release => {
                self.held = None;
                return None;
            }
            RangeInput::Cancel => {
                self.held = None;
                let before = self.before.take()?;
                let changed = before != (self.low, self.high);
                (self.low, self.high) = before;
                return changed.then_some(before);
            }
        };
        let place = match end {
            RangeEnd::Low => &mut self.low,
            RangeEnd::High => &mut self.high,
        };
        let changed = place.to_bits() != value.to_bits();
        *place = value;
        changed.then_some((self.low, self.high))
    }
}

pub struct RangeSlider<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    thumb_names: Option<(String, String)>,
    state: RangeState,
    steps: Steps,
    least_gap: f64,
    length: f32,
    vertical: bool,
    ticks: Option<f64>,
    thumb: ThumbShape,
    disabled: bool,
}

/// A track with two thumbs, the stretch between them filled. A press takes the nearer thumb, which stops at the other
/// one, and is dragged as that of a [`slider`](fn@crate::slider); each thumb is a Tab stop (`<key>-low`, `<key>-high`) and moves by the keys of a [`slider`](fn@crate::slider).
pub fn range_slider<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    state: &RangeState,
    range: RangeInclusive<f64>,
) -> RangeSlider<'a> {
    RangeSlider {
        cx,
        key,
        name: name.into(),
        thumb_names: None,
        state: *state,
        steps: Steps::over(&range),
        least_gap: 0.0,
        length: DEFAULT_LENGTH,
        vertical: false,
        ticks: None,
        thumb: ThumbShape::default(),
        disabled: false,
    }
}

impl RangeSlider<'_> {
    /// What a screen reader calls each thumb ("Price from", "Price to"); both have the name of the slider otherwise.
    #[must_use]
    pub fn thumb_names(mut self, low: impl Into<String>, high: impl Into<String>) -> Self {
        self.thumb_names = Some((low.into(), high.into()));
        self
    }

    /// As [`crate::Slider::step`].
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.steps = self.steps.by(step);
        self
    }

    /// How near the thumbs come to each other, up to the next step where it is no whole number of them; 0 by default,
    /// where they meet.
    #[must_use]
    pub fn least_gap(mut self, gap: f64) -> Self {
        self.least_gap = gap.max(0.0);
        self
    }

    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.length = width;
        self.vertical = false;
        self
    }

    /// As [`crate::Slider::vertical`].
    #[must_use]
    pub fn vertical(mut self, height: f32) -> Self {
        self.length = height;
        self.vertical = true;
        self
    }

    /// As [`crate::Slider::logarithmic`].
    #[must_use]
    pub fn logarithmic(mut self, smallest: f64) -> Self {
        self.steps.scale = SliderScale::Logarithmic { smallest };
        self
    }

    /// As [`crate::Slider::ticks`].
    #[must_use]
    pub fn ticks(mut self, every: f64) -> Self {
        self.ticks = Some(every);
        self
    }

    #[must_use]
    pub fn thumb(mut self, shape: ThumbShape) -> Self {
        self.thumb = shape;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Finishes the widget; every press, drag and key sends `on_input`, which the application gives to
    /// [`RangeState::apply`].
    pub fn build<Msg: 'static>(self, on_input: impl Fn(RangeInput) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let on_input: Arc<dyn Fn(RangeInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let track = Track {
            length: self.length,
            thumb: THUMB,
            thickness: TRACK,
            vertical: self.vertical,
            from_right: self.cx.direction() == WritingDirection::Rtl,
            shape: self.thumb,
        };
        let thumbs = Thumbs {
            low: self.steps.snap(self.state.low),
            high: self.steps.snap(self.state.high),
            least_gap: self.least_gap,
            steps: self.steps,
        };
        if let Some(held) = self.state.held {
            self.cx.focus_on_show(self.thumb_key(held.end).as_str());
        }
        let held = self.state.held;
        let focused = self.focused_end();
        let direction = self.cx.direction();
        let (pressed, dragged, keyed) = (Arc::clone(&on_input), Arc::clone(&on_input), Arc::clone(&on_input));
        let (low, high) = (self.steps.fraction(thumbs.low), self.steps.fraction(thumbs.high));
        let (track_color, fill_color) = if self.disabled {
            (color::BORDER, color::ON_SURFACE_MUTED)
        } else {
            (color::BORDER, color::ACCENT)
        };
        let ticks = self
            .ticks
            .map_or_else(Vec::new, |every| track.ticks(self.key, self.steps, every));
        Element::new(self.key, Role::Group)
            .named(self.name.clone())
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                size: track.size(),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .drags_along(track.axis())
            // The thumbs are the Tab stops.
            .keeps_focus()
            .on_pointer_down(move |press| {
                pressed(thumbs.taken_at(track.fraction_at(press.x, press.y), track.thumb_fraction()))
            })
            .on_drag(move |drag| {
                let at = track.fraction_at(drag.slowed.0, drag.slowed.1);
                let Held { end, beside } = held.unwrap_or_else(|| Held {
                    end: thumbs.nearest(at),
                    beside: 0.0,
                });
                let value = thumbs.steps.value_at(at - beside);
                match thumbs.parted(value).filter(|_| drag.started) {
                    Some(end) => dragged(RangeInput::Press {
                        end,
                        value: thumbs.bounded(end, value),
                        beside,
                    }),
                    None => dragged(RangeInput::Move(end, thumbs.bounded(end, value))),
                }
            })
            .on_pointer_up(on_input(RangeInput::Release))
            .on_drag_cancel(on_input(RangeInput::Cancel))
            // Here and not on the thumbs: a node that hears keys takes the pointer too, and a drag has to start on
            // the track, which stays in place. A key nobody takes goes up from the thumb.
            .on_key(move |key, _| {
                let end = focused?;
                let value = thumbs.steps.key(key.along_text(direction), thumbs.value(end))?;
                Some(keyed(RangeInput::Move(end, thumbs.bounded(end, value))))
            })
            .with_children(ticks)
            .with_children([
                track.line(NodeKey::joined(self.key, "-track"), (0.0, self.length), track_color),
                track.fill(
                    NodeKey::joined(self.key, "-fill"),
                    (track.center(low), track.center(high)),
                    fill_color,
                ),
                self.thumb_element(RangeEnd::Low, &track, thumbs, Arc::clone(&on_input)),
                self.thumb_element(RangeEnd::High, &track, thumbs, on_input),
            ])
    }

    fn thumb_key(&self, end: RangeEnd) -> NodeKey {
        NodeKey::joined(
            self.key,
            match end {
                RangeEnd::Low => "-low",
                RangeEnd::High => "-high",
            },
        )
    }

    fn focused_end(&self) -> Option<RangeEnd> {
        let focused = self.cx.focused()?.key;
        [RangeEnd::Low, RangeEnd::High]
            .into_iter()
            .find(|&end| self.thumb_key(end).as_str() == focused)
    }

    fn thumb_name(&self, end: RangeEnd) -> String {
        match (&self.thumb_names, end) {
            (Some((low, _)), RangeEnd::Low) => low.clone(),
            (Some((_, high)), RangeEnd::High) => high.clone(),
            (None, _) => self.name.clone(),
        }
    }

    fn thumb_element<Msg: 'static>(
        &self,
        end: RangeEnd,
        track: &Track,
        thumbs: Thumbs,
        on_input: Arc<dyn Fn(RangeInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let value = thumbs.value(end);
        let thumb_color = if self.disabled {
            color::ON_SURFACE_MUTED
        } else {
            color::ACCENT
        };
        track
            .thumb(self.thumb_key(end), thumbs.steps.fraction(value), thumb_color)
            .role(Role::Slider)
            .named(self.thumb_name(end))
            .state(State {
                value: Some(Value::Number(value)),
                extent: Some(Box::new(Extent::Number(thumbs.limits(end)))),
                disabled: self.disabled,
                ..State::default()
            })
            .on_set_value(move |value| on_input(RangeInput::Move(end, thumbs.bounded(end, thumbs.steps.snap(value)))))
    }
}

/// Both thumbs as they are drawn, and what keeps one from passing the other.
#[derive(Clone, Copy)]
struct Thumbs {
    low: f64,
    high: f64,
    least_gap: f64,
    steps: Steps,
}

impl Thumbs {
    fn value(&self, end: RangeEnd) -> f64 {
        match end {
            RangeEnd::Low => self.low,
            RangeEnd::High => self.high,
        }
    }

    /// What a thumb can be moved to while the other stays.
    fn limits(&self, end: RangeEnd) -> Limits {
        let mut limits = self.steps.limits();
        limits.min = Some(self.bounded(end, self.steps.min));
        limits.max = Some(self.bounded(end, self.steps.max));
        limits
    }

    /// The thumb nearer to `fraction` of the track; of two in one place the one that goes that way.
    fn nearest(&self, fraction: f64) -> RangeEnd {
        let (low, high) = (self.steps.fraction(self.low), self.steps.fraction(self.high));
        let middle = f64::midpoint(low, high);
        // Two thumbs at the very end are parted only by the low one.
        if fraction < middle || low >= 1.0 {
            RangeEnd::Low
        } else {
            RangeEnd::High
        }
    }

    /// What a press at `fraction` does: a thumb it is on, `size` of the track wide, stays where it is.
    fn taken_at(&self, fraction: f64, size: f64) -> RangeInput {
        let end = self.nearest(fraction);
        let beside = fraction - self.steps.fraction(self.value(end));
        if beside.abs() <= size / 2.0 {
            return RangeInput::Press {
                end,
                value: self.value(end),
                beside,
            };
        }
        RangeInput::Press {
            end,
            value: self.bounded(end, self.steps.value_at(fraction)),
            beside: 0.0,
        }
    }

    /// Of two thumbs in one place the one that can go to `value`: which was pressed says nothing there.
    fn parted(&self, value: f64) -> Option<RangeEnd> {
        let together = self.low.to_bits() == self.high.to_bits();
        match value.total_cmp(&self.low) {
            Ordering::Less if together => Some(RangeEnd::Low),
            Ordering::Greater if together => Some(RangeEnd::High),
            _ => None,
        }
    }

    /// `value` for the thumb `end`, stopped by the other thumb; an end of the range wins over the gap.
    fn bounded(&self, end: RangeEnd, value: f64) -> f64 {
        match end {
            RangeEnd::Low => value.min(self.steps.at_most(self.high - self.least_gap)),
            RangeEnd::High => value.max(self.steps.at_least(self.low + self.least_gap)),
        }
    }
}

#[cfg(test)]
#[path = "range_slider_tests.rs"]
mod tests;
