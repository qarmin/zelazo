//! A number a user edits: which values it takes, how it is written and read, and the draft while it is typed.

use std::ops::RangeInclusive;

use zelazo_ir::Limits;

/// The most digits after the point a [`NumberSpec`] writes; an `f64` holds no more than about 15 digits in all.
const MAX_DECIMALS: usize = 12;
/// How near a whole number `step * 10^decimals` has to be for the step to be written with that many decimals.
const DECIMALS_TOLERANCE: f64 = 1e-9;
/// How many pixels a drag needs from one end of a range to the other at least, so a short range is not crossed by a
/// twitch.
const RANGE_PIXELS: f64 = 300.0;
/// A held Shift makes a drag this many times slower.
const FINE_DRAG: f64 = 10.0;
/// The pointer has to go this far before a press is a drag of the number and not a click with an unsteady hand.
const DRAG_THRESHOLD: f32 = 4.0;
/// How many steps Page Up and Page Down take.
const PAGE_STEPS: i32 = 10;
/// What Rust writes before the decimals.
const POINT: char = '.';
/// The typographic minus sign, which text copied from a document has instead of the hyphen.
const MINUS_SIGN: char = '\u{2212}';

/// The values a number takes and how they are written: shared by the widget that shows it and the state that changes.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberSpec {
    range: RangeInclusive<f64>,
    step: f64,
    decimals: usize,
    mark: char,
    speed: Option<f64>,
    prefix: String,
    suffix: String,
}

impl NumberSpec {
    /// Whole numbers in `range`; an end may be infinite.
    pub fn new(range: RangeInclusive<f64>) -> Self {
        Self {
            range,
            step: 1.0,
            decimals: 0,
            mark: POINT,
            speed: None,
            prefix: String::new(),
            suffix: String::new(),
        }
    }

    /// What an arrow key adds and what a drag rounds to; the number is written with the decimals the step has (0.25
    /// with two) unless `decimals` says otherwise. A step that is not a positive number leaves the one before.
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        if step.is_finite() && step > 0.0 {
            self.step = step;
            self.decimals = decimals_of(step);
        }
        self
    }

    /// Digits after the point; a typed number is rounded to them.
    #[must_use]
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals.min(MAX_DECIMALS);
        self
    }

    /// What stands before the decimals where the number is shown and typed: a comma in most of Europe
    /// (`zelazo_i18n::Locale::decimal_mark`), a point otherwise.
    #[must_use]
    pub fn decimal_mark(mut self, mark: char) -> Self {
        self.mark = mark;
        self
    }

    /// What a pixel of a drag adds; by default a step, or less where that would cross the range in under 300 pixels.
    /// What is no finite number leaves the speed before.
    #[must_use]
    pub fn speed(mut self, per_pixel: f64) -> Self {
        if per_pixel.is_finite() {
            self.speed = Some(per_pixel);
        }
        self
    }

    /// Written before the number, such as `x: `.
    #[must_use]
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Written after the number, such as ` mm` or `%`.
    #[must_use]
    pub fn suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self
    }

    pub fn range(&self) -> &RangeInclusive<f64> {
        &self.range
    }

    /// The digits of `value` alone, as they are typed.
    pub fn digits(&self, value: f64) -> String {
        let text = format!("{value:.*}", self.decimals);
        let text = match text.strip_prefix('-') {
            Some(rest) if rest.chars().all(|c| matches!(c, '0' | POINT)) => rest.to_owned(),
            _ => text,
        };
        if self.mark == POINT {
            text
        } else {
            text.replace(POINT, self.mark.encode_utf8(&mut [0; 4]))
        }
    }

    /// `value` with its prefix and suffix.
    pub fn text(&self, value: f64) -> String {
        format!("{}{}{}", self.prefix, self.digits(value), self.suffix)
    }

    /// The number `text` says, inside the range and rounded to the decimals; `None` when it is not a number. The
    /// prefix and the suffix may be there, and a comma and a point are both taken before the decimals.
    pub fn read(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        let text = text.strip_prefix(self.prefix.trim()).unwrap_or(text);
        let text = text.strip_suffix(self.suffix.trim()).unwrap_or(text).trim();
        let plain = text.replace(MINUS_SIGN, "-").replace([',', self.mark], ".");
        let value: f64 = plain.parse().ok()?;
        value.is_finite().then(|| self.fit(value))
    }

    /// `value` inside the range and rounded to the decimals; not a number is the start of the range, or
    /// the value nearest to 0 where it has no start.
    pub fn fit(&self, value: f64) -> f64 {
        let rounded = round_to(value, self.decimals);
        if rounded.is_nan() {
            return self.clamp(self.origin());
        }
        // A small negative number rounds to -0.0, which would be written and compared as another value than 0.
        self.clamp(rounded) + 0.0
    }

    fn clamp(&self, value: f64) -> f64 {
        value.min(*self.range.end()).max(*self.range.start())
    }

    /// Where steps are counted from: the start of the range, or 0 when it has none.
    fn origin(&self) -> f64 {
        Some(*self.range.start())
            .filter(|start| start.is_finite())
            .unwrap_or(0.0)
    }

    pub(crate) fn limits(&self) -> Limits {
        Limits::new(*self.range.start(), *self.range.end(), self.step)
    }

    fn on_nearest_step(&self, value: f64) -> f64 {
        let origin = self.origin();
        self.fit(origin + ((value - origin) / self.step).round() * self.step)
    }

    fn per_pixel(&self) -> f64 {
        self.speed.unwrap_or_else(|| {
            let span = self.range.end() - self.range.start();
            if span.is_finite() {
                self.step.min(span / RANGE_PIXELS)
            } else {
                self.step
            }
        })
    }
}

pub(crate) fn round_to(value: f64, decimals: usize) -> f64 {
    let scale = 10_f64.powi(decimals as i32);
    let scaled = value * scale;
    if scaled.is_finite() {
        scaled.round() / scale
    } else {
        value
    }
}

/// How many decimals write `value`, none for 0.
pub(crate) fn decimals_of(value: f64) -> usize {
    if value == 0.0 {
        return 0;
    }
    (0..MAX_DECIMALS)
        .find(|&decimals| {
            let scaled = value.abs() * 10_f64.powi(decimals as i32);
            scaled.round() >= 1.0 && (scaled - scaled.round()).abs() < DECIMALS_TOLERANCE * scaled
        })
        .unwrap_or(MAX_DECIMALS)
}

/// What the user did to a number.
#[derive(Clone, Debug, PartialEq)]
pub enum NumberInput {
    /// The pointer moved sideways with the button down; `fine` with Shift held.
    Drag { dx: f32, started: bool, fine: bool },
    /// The button went up after a drag.
    Drop,
    /// The number was clicked, or Enter or Space pressed on it: it opens for typing, selected.
    Edit,
    /// A character was typed on the number: it opens with that instead of the old digits.
    Type(char),
    /// The text of the open field.
    Text(String),
    /// Enter, or the focus went elsewhere: the draft becomes the value when it reads as a number.
    Commit,
    /// Escape, or a drag that was taken away: the value is again what it was before the typing or the drag.
    Cancel,
    /// The number given outright, by a screen reader or a script.
    Set(f64),
    /// So many steps up, or down when negative.
    Step(i32),
    /// The start (`false`) or the end of the range.
    End(bool),
}

impl NumberInput {
    pub(crate) const PAGE_UP: Self = Self::Step(PAGE_STEPS);
    pub(crate) const PAGE_DOWN: Self = Self::Step(-PAGE_STEPS);
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    /// The value before the drag.
    from: f64,
    /// The value before rounding to a step, so that slow moves add up.
    exact: f64,
    /// How far the pointer is from where the button went down.
    offset: f32,
    /// The pointer went past the threshold, so this is no click any more.
    moved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draft {
    text: String,
    /// The draft began as the whole old number, which the field shows selected.
    selected: bool,
}

/// A number and what is going on with it: a drag, or the text typed for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NumberState {
    pub value: f64,
    drag: Option<Drag>,
    draft: Option<Draft>,
}

impl NumberState {
    pub fn new(value: f64) -> Self {
        Self {
            value,
            drag: None,
            draft: None,
        }
    }

    /// The text being typed; `None` while the number only shows.
    pub fn draft(&self) -> Option<&str> {
        self.draft.as_ref().map(|draft| draft.text.as_str())
    }

    pub(crate) fn opened_selected(&self) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.selected)
    }

    /// Whether the pointer is changing the number now: an undo history keeps one entry for the whole drag.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some_and(|drag| drag.moved)
    }

    /// Takes an input; returns the new value when it changed.
    pub fn apply(&mut self, input: NumberInput, spec: &NumberSpec) -> Option<f64> {
        match input {
            NumberInput::Drag { dx, started, fine } => self.drag_by(dx, started, fine, spec),
            NumberInput::Drop => {
                if self.drag.take().is_some_and(|drag| !drag.moved) {
                    self.open(spec);
                }
                None
            }
            NumberInput::Edit => {
                self.open(spec);
                None
            }
            NumberInput::Type(character) => {
                self.draft = Some(Draft {
                    text: character.to_string(),
                    selected: false,
                });
                None
            }
            NumberInput::Text(text) => {
                if let Some(draft) = &mut self.draft {
                    draft.text = text;
                }
                None
            }
            NumberInput::Commit => {
                let typed = self.draft.take()?;
                // The digits left as they were keep a value that has more of them than are shown.
                if typed.text == spec.digits(self.value) {
                    return None;
                }
                self.take(spec.read(&typed.text)?)
            }
            NumberInput::Cancel => {
                self.draft = None;
                let drag = self.drag.take()?;
                self.take(drag.from)
            }
            NumberInput::Step(steps) => {
                let from = self.typed(spec);
                self.jump(spec.fit(from + f64::from(steps) * spec.step), spec)
            }
            NumberInput::Set(value) => self.jump(spec.fit(value), spec),
            NumberInput::End(high) => {
                let end = if high { spec.range.end() } else { spec.range.start() };
                if end.is_finite() { self.jump(*end, spec) } else { None }
            }
        }
    }

    fn open(&mut self, spec: &NumberSpec) {
        self.draft = Some(Draft {
            text: spec.digits(self.value),
            selected: true,
        });
    }

    /// What the draft says while it reads as a number, else the value.
    fn typed(&self, spec: &NumberSpec) -> f64 {
        self.draft
            .as_ref()
            .and_then(|draft| spec.read(&draft.text))
            .unwrap_or(self.value)
    }

    /// A new value from the keys, which an open field shows too.
    fn jump(&mut self, value: f64, spec: &NumberSpec) -> Option<f64> {
        if let Some(draft) = &mut self.draft {
            draft.text = spec.digits(value);
        }
        self.take(value)
    }

    fn drag_by(&mut self, dx: f32, started: bool, fine: bool, spec: &NumberSpec) -> Option<f64> {
        let begun = self.drag.filter(|_| !started);
        let mut drag = begun.unwrap_or(Drag {
            from: self.value,
            exact: self.value,
            offset: 0.0,
            moved: false,
        });
        drag.offset += dx;
        // The move that passes the threshold brings what was held back before it.
        let pixels = if drag.moved { dx } else { drag.offset };
        drag.moved |= drag.offset.abs() >= DRAG_THRESHOLD;
        if drag.moved {
            let speed = spec.per_pixel() / if fine { FINE_DRAG } else { 1.0 };
            drag.exact = spec.clamp(drag.exact + f64::from(pixels) * speed);
        }
        self.drag = Some(drag);
        if drag.moved {
            self.take(spec.on_nearest_step(drag.exact))
        } else {
            None
        }
    }

    fn take(&mut self, value: f64) -> Option<f64> {
        let changed = value.to_bits() != self.value.to_bits();
        self.value = value;
        changed.then_some(value)
    }
}

#[cfg(test)]
#[path = "number_tests.rs"]
mod tests;
