use std::{ops::RangeInclusive, sync::Arc};

use zelazo_app::{DragMove, Element, EventData, Handler};
use zelazo_ir::{
    EventKind, Extent, LayoutStyle, NodeKey, Role, State, Value,
    tokens::{color, radius},
};

use crate::{
    slider_track::{SliderScale, Steps, THUMB, TRACK, ThumbShape, Track},
    style::focus_frame,
};

pub(crate) const DEFAULT_LENGTH: f32 = 200.0;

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

/// The part of the track in the fill color.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SliderFill {
    /// From the start of the range to the thumb.
    #[default]
    FromStart,
    /// From this value to the thumb, on either side of it: a balance or a correction around 0.
    From(f64),
    /// None: the slider is a place on a scale, not an amount.
    None,
}

/// A value picked along a track: a press beside the thumb brings it under the pointer, a drag moves it from where it
/// was taken, ten times slower while Shift is held, the keys step it. Escape during a drag brings back the value it began
/// with. One focus target.
pub struct Slider {
    key: String,
    name: String,
    value: f64,
    steps: Steps,
    length: f32,
    vertical: bool,
    fill: SliderFill,
    ticks: Option<f64>,
    thumb: ThumbShape,
    disabled: bool,
    look: Option<SliderLook>,
}

pub fn slider(key: impl Into<String>, name: impl Into<String>, value: f64, range: RangeInclusive<f64>) -> Slider {
    Slider {
        key: key.into(),
        name: name.into(),
        value,
        steps: Steps::over(&range),
        length: DEFAULT_LENGTH,
        vertical: false,
        fill: SliderFill::default(),
        ticks: None,
        thumb: ThumbShape::default(),
        disabled: false,
        look: None,
    }
}

impl Slider {
    /// The values are multiples of `step` from the start of the range (1 by default) and the end of the range, also
    /// where it lies between two of them; 0 takes every value.
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.steps = self.steps.by(step);
        self
    }

    /// The width of the track; the slider maps pointer positions along it.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.length = width;
        self.vertical = false;
        self
    }

    /// Stands upright, `height` high, with the start of the range at the bottom.
    #[must_use]
    pub fn vertical(mut self, height: f32) -> Self {
        self.length = height;
        self.vertical = true;
        self
    }

    /// Every decade takes the same room on the track: a frequency, a zoom, a size from bytes to gigabytes. `smallest`
    /// matters where the range holds 0, which has no logarithm: values below it in size are spread evenly.
    #[must_use]
    pub fn logarithmic(mut self, smallest: f64) -> Self {
        self.steps.scale = SliderScale::Logarithmic { smallest };
        self
    }

    #[must_use]
    pub fn fill(mut self, fill: SliderFill) -> Self {
        self.fill = fill;
        self
    }

    /// A line across the track at every multiple of `every` from the start of the range; none where they would stand
    /// closer than 4 px.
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

    /// The ends of the filled stretch, `None` without a fill.
    fn filled(&self, track: &Track, track_start: f32, thumb: f64) -> Option<(f32, f32)> {
        let end = track.center(thumb);
        match self.fill {
            SliderFill::FromStart => Some((track_start, end)),
            SliderFill::From(origin) => {
                let start = track.center(self.steps.fraction(origin));
                Some((start.min(end), start.max(end)))
            }
            SliderFill::None => None,
        }
    }

    pub fn on_change<Msg: 'static>(self, map: impl Fn(f64) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let steps = self.steps;
        let value = steps.snap(self.value);
        let track = Track {
            length: self.length,
            thumb: self.look.map_or(THUMB, |look| look.thumb_size),
            thickness: self.look.map_or(TRACK, |look| look.track_height),
            vertical: self.vertical,
            from_right: false,
            shape: self.thumb,
        };
        let at = move |x: f32, y: f32| steps.value_at(track.fraction_at(x, y));
        let dragged = move |drag: &DragMove| {
            match drag.began {
                // From the value and not from the thumb, which is drawn on whole pixels.
                Some(began) if drag.on_grip => steps.value_at(steps.fraction(began) + track.fraction_of(drag.way)),
                _ => at(drag.slowed.0, drag.slowed.1),
            }
        };
        // One closure for every event, so a slider costs one allocation for its messages and not one each.
        let handler: Arc<dyn Fn(&EventData) -> Option<Msg> + Send + Sync> =
            Arc::new(move |data: &EventData| match data {
                // On the thumb: it stays.
                EventData::PointerDown(press) if press.on_grip => Some(map(value)),
                EventData::PointerDown(press) => Some(map(at(press.x, press.y))),
                EventData::Drag(drag) => Some(map(dragged(drag))),
                EventData::Key { key, .. } => steps.key(*key, value).map(&map),
                EventData::SetValue(value) => Some(map(steps.snap(*value))),
                _ => None,
            });
        let (track_color, fill_color, thumb_color) = match (self.disabled, self.look) {
            (true, _) => (color::BORDER, color::BORDER, color::ON_SURFACE_MUTED),
            (false, Some(look)) => (look.track, look.fill, look.thumb),
            (false, None) => (color::BORDER, color::ACCENT, color::ACCENT),
        };
        let (track_start, track_end) = if self.look.is_some() {
            (track.center(0.0), track.center(1.0))
        } else {
            (0.0, self.length)
        };
        let fraction = steps.fraction(value);
        let ticks = self
            .ticks
            .map_or_else(Vec::new, |every| track.ticks(&self.key, steps, every));
        let part = |name: &str| NodeKey::joined(&self.key, name);
        let line = || track.line(part("-track"), (track_start, track_end), track_color);
        let thumb = || track.thumb(part("-thumb"), fraction, thumb_color).grip();
        let filled = self.filled(&track, track_start, fraction);
        let slider = Element::new(self.key.as_str(), Role::Slider)
            .named(self.name)
            .state(State {
                value: Some(Value::Number(value)),
                extent: Some(Box::new(Extent::Number(steps.limits()))),
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                size: track.size(),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(focus_frame(radius::FULL))
            .on_event(Handler::Map(Arc::clone(&handler)), EventKind::PointerDown)
            .on_event(Handler::Map(Arc::clone(&handler)), EventKind::Drag)
            .on_event(Handler::Map(Arc::clone(&handler)), EventKind::Key)
            .on_event(Handler::Map(handler), EventKind::SetValue)
            .drags_along(track.axis())
            .with_children(ticks);
        // An array says how many come, so the list is made once: pages of a thousand sliders exist.
        match filled {
            Some(ends) => slider.with_children([line(), track.fill(part("-fill"), ends, fill_color), thumb()]),
            None => slider.with_children([line(), thumb()]),
        }
    }
}

#[cfg(test)]
#[path = "slider_tests.rs"]
mod tests;
