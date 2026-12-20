use std::{ops::RangeInclusive, sync::Arc};

use zelazo_app::{Element, EventData, Handler, Key};
use zelazo_ir::{
    Dimension, Edges, EventKind, LayoutStyle, NodeKey, Position, Role, Size, State, Value,
    tokens::{color, radius},
};

use crate::style::{boxed, focus_frame};

pub const SLIDER_HEIGHT: f32 = 24.0;
const THUMB: f32 = 16.0;
const TRACK: f32 = 4.0;

/// How a slider is drawn when the theme's accent and border colors and the default sizes are not what the design asks for.
/// Colors are tokens (`color.slider_fill`); the thumb size also moves where the track starts and ends: the track runs
/// from the middle of the thumb at the start to its middle at the end, as in the Slint and Material sliders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderLook {
    pub fill: &'static str,
    pub track: &'static str,
    pub thumb: &'static str,
    pub thumb_size: f32,
    pub track_height: f32,
}

/// A value picked along a track: a press or a drag puts it under the pointer, the keys step it. One focus target.
pub struct Slider {
    key: String,
    name: String,
    value: f64,
    range: RangeInclusive<f64>,
    step: f64,
    width: f32,
    disabled: bool,
    look: Option<SliderLook>,
}

pub fn slider(key: impl Into<String>, name: impl Into<String>, value: f64, range: RangeInclusive<f64>) -> Slider {
    Slider {
        key: key.into(),
        name: name.into(),
        value,
        range,
        step: 1.0,
        width: 200.0,
        disabled: false,
        look: None,
    }
}

/// The values a slider moves between: steps of `step` from the start of the range, never outside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl Steps {
    pub fn snap(self, value: f64) -> f64 {
        if !value.is_finite() {
            return self.min;
        }
        let snapped = if self.step > 0.0 {
            self.min + ((value - self.min) / self.step).round() * self.step
        } else {
            value
        };
        snapped.clamp(self.min, self.max.max(self.min))
    }

    /// Where `value` sits along the range, 0 to 1.
    pub fn fraction(self, value: f64) -> f64 {
        let span = self.max - self.min;
        if span > 0.0 {
            ((value - self.min) / span).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The new value for a key, or `None` for keys a slider leaves alone.
    pub fn key(self, key: Key, value: f64) -> Option<f64> {
        let page = self.step * 10.0;
        Some(self.snap(match key {
            Key::Left | Key::Down => value - self.step,
            Key::Right | Key::Up => value + self.step,
            Key::PageDown => value - page,
            Key::PageUp => value + page,
            Key::Home => self.min,
            Key::End => self.max,
            _ => return None,
        }))
    }
}

impl Slider {
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// The width of the track; the slider maps pointer positions along it.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Draws the slider as `look` says; a disabled slider keeps the disabled colors.
    #[must_use]
    pub fn look(mut self, look: SliderLook) -> Self {
        self.look = Some(look);
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn steps(&self) -> Steps {
        Steps {
            min: *self.range.start(),
            max: *self.range.end(),
            step: self.step,
        }
    }

    pub fn on_change<Msg: 'static>(self, map: impl Fn(f64) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let steps = self.steps();
        let value = steps.snap(self.value);
        let thumb_size = self.look.map_or(THUMB, |look| look.thumb_size);
        let track_height = self.look.map_or(TRACK, |look| look.track_height);
        let travel = (self.width - thumb_size).max(1.0);
        let left = steps.fraction(value) as f32 * travel;
        let at =
            move |x: f32| steps.snap(steps.min + f64::from((x - thumb_size / 2.0) / travel) * (steps.max - steps.min));
        // One closure for the three events, so a slider costs one allocation for its messages and not one each.
        let handler: Arc<dyn Fn(&EventData) -> Option<Msg> + Send + Sync> =
            Arc::new(move |data: &EventData| match data {
                EventData::PointerDown(press) => Some(map(at(press.x))),
                EventData::Drag(drag) => Some(map(at(drag.x))),
                EventData::Key { key, .. } => steps.key(*key, value).map(&map),
                _ => None,
            });
        let (track, fill, thumb) = match (self.disabled, self.look) {
            (true, _) => (color::BORDER, color::BORDER, color::ON_SURFACE_MUTED),
            (false, Some(look)) => (look.track, look.fill, look.thumb),
            (false, None) => (color::BORDER, color::ACCENT, color::ACCENT),
        };
        let (track_start, track_width) = if self.look.is_some() {
            (thumb_size / 2.0, travel)
        } else {
            (0.0, self.width)
        };
        Element::new(self.key.as_str(), Role::Slider)
            .named(self.name)
            .state(State {
                value: Some(Value::Number(value)),
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(self.width),
                    height: Dimension::Px(SLIDER_HEIGHT),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(focus_frame(radius::FULL))
            .on_event(Handler::Map(Arc::clone(&handler)), EventKind::PointerDown)
            .on_event(Handler::Map(Arc::clone(&handler)), EventKind::Drag)
            .on_event(Handler::Map(handler), EventKind::Key)
            .with_children([
                part(
                    NodeKey::joined(&self.key, "-track"),
                    track_start,
                    track_width,
                    track_height,
                )
                .style(boxed(track, None, radius::FULL)),
                part(
                    NodeKey::joined(&self.key, "-fill"),
                    track_start,
                    left + thumb_size / 2.0 - track_start,
                    track_height,
                )
                .style(boxed(fill, None, radius::FULL).part()),
                part(NodeKey::joined(&self.key, "-thumb"), left, thumb_size, thumb_size)
                    .style(boxed(thumb, None, radius::FULL).part()),
            ])
    }
}

/// A piece of the slider, centred vertically.
fn part<Msg>(key: NodeKey, left: f32, width: f32, height: f32) -> Element<Msg> {
    Element::container(key).layout(LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some((SLIDER_HEIGHT - height) / 2.0),
            left: Some(left),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS: Steps = Steps {
        min: 0.0,
        max: 255.0,
        step: 5.0,
    };

    #[test]
    fn values_snap_to_steps_inside_the_range() {
        assert_eq!(STEPS.snap(12.4), 10.0);
        assert_eq!(STEPS.snap(-3.0), 0.0);
        assert_eq!(STEPS.snap(300.0), 255.0);
        assert_eq!(STEPS.snap(f64::NAN), 0.0);
        assert_eq!(STEPS.fraction(127.5), 0.5);
    }

    #[test]
    fn keys_step_page_and_jump_to_the_ends() {
        assert_eq!(STEPS.key(Key::Right, 100.0), Some(105.0));
        assert_eq!(STEPS.key(Key::Down, 0.0), Some(0.0));
        assert_eq!(STEPS.key(Key::PageUp, 100.0), Some(150.0));
        assert_eq!(STEPS.key(Key::End, 3.0), Some(255.0));
        assert_eq!(STEPS.key(Key::Tab, 3.0), None);
    }
}
