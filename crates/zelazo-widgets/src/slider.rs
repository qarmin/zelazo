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

/// A value picked along a track: a press or a drag puts it under the pointer, the keys step it. One focus target.
pub struct Slider {
    key: String,
    name: String,
    value: f64,
    range: RangeInclusive<f64>,
    step: f64,
    width: f32,
    disabled: bool,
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
        let travel = (self.width - THUMB).max(1.0);
        let left = steps.fraction(value) as f32 * travel;
        let at = move |x: f32| steps.snap(steps.min + f64::from((x - THUMB / 2.0) / travel) * (steps.max - steps.min));
        // One closure for the three events, so a slider costs one allocation for its messages and not one each.
        let handler: Arc<dyn Fn(&EventData) -> Option<Msg> + Send + Sync> =
            Arc::new(move |data: &EventData| match data {
                EventData::PointerDown(press) => Some(map(at(press.x))),
                EventData::Drag(drag) => Some(map(at(drag.x))),
                EventData::Key { key, .. } => steps.key(*key, value).map(&map),
                _ => None,
            });
        let (fill, thumb) = if self.disabled {
            (color::BORDER, color::ON_SURFACE_MUTED)
        } else {
            (color::ACCENT, color::ACCENT)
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
                part(NodeKey::joined(&self.key, "-track"), 0.0, self.width, TRACK).style(boxed(
                    color::BORDER,
                    None,
                    radius::FULL,
                )),
                part(NodeKey::joined(&self.key, "-fill"), 0.0, left + THUMB / 2.0, TRACK)
                    .style(boxed(fill, None, radius::FULL).part()),
                part(NodeKey::joined(&self.key, "-thumb"), left, THUMB, THUMB)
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
