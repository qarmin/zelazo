//! A whole number in a field between two buttons that step it, as Qt's and Slint's `SpinBox`. Typing edits a draft that
//! becomes the value once it reads as a number in range (until then the field shows itself invalid); the buttons, Up
//! and Down step the value and stop at the ends of the range.

use std::{ops::RangeInclusive, sync::Arc};

use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::{Align, Dimension, Edges, LayoutStyle, Limits, NodeKey, Role, Size, State};

use crate::{
    button::button,
    ext::ElementExt,
    text_input::{FieldLook, text_input},
};

const FIELD_WIDTH: f32 = 72.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpinInput {
    Up,
    Down,
    /// The number given outright, by a screen reader or a script.
    Set(i64),
    /// The field's text as typed.
    Text(String),
}

/// The value and the text of the field, which may hold a draft that is not a value yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpinBoxState {
    pub value: i64,
    pub text: String,
}

impl SpinBoxState {
    pub fn new(value: i64) -> Self {
        Self {
            value,
            text: value.to_string(),
        }
    }

    /// Takes an input in `range`, stepping by `step`; returns the new value when it changed.
    pub fn apply(&mut self, input: SpinInput, range: &RangeInclusive<i64>, step: i64) -> Option<i64> {
        let next = match input {
            SpinInput::Up => self.value.saturating_add(step),
            SpinInput::Down => self.value.saturating_sub(step),
            SpinInput::Set(value) => value,
            SpinInput::Text(text) => {
                let typed = read(&text, range);
                self.text = text;
                let value = typed?;
                return self.take(value);
            }
        };
        let next = next.clamp(*range.start(), *range.end());
        self.text = next.to_string();
        self.take(next)
    }

    /// Whether the text of the field reads as a value in `range`.
    pub fn is_valid(&self, range: &RangeInclusive<i64>) -> bool {
        read(&self.text, range).is_some()
    }

    fn take(&mut self, value: i64) -> Option<i64> {
        let changed = value != self.value;
        self.value = value;
        changed.then_some(value)
    }
}

/// A step button as wide as it is high, whichever sign it shows.
fn square(mut node: zelazo_ir::Node) -> zelazo_ir::Node {
    if let Dimension::Px(height) = node.layout.min_size.height {
        node.layout.size.width = Dimension::Px(height);
    }
    node.layout.padding.left = 0.0;
    node.layout.padding.right = 0.0;
    node.layout.shrink = 0.0;
    node
}

fn read(text: &str, range: &RangeInclusive<i64>) -> Option<i64> {
    text.trim().parse().ok().filter(|value| range.contains(value))
}

pub struct SpinBox<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    state: &'a SpinBoxState,
    range: RangeInclusive<i64>,
    disabled: bool,
    field_width: f32,
}

pub fn spin_box<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    state: &'a SpinBoxState,
    range: RangeInclusive<i64>,
) -> SpinBox<'a> {
    SpinBox {
        cx,
        key,
        name: name.into(),
        state,
        range,
        disabled: false,
        field_width: FIELD_WIDTH,
    }
}

impl SpinBox<'_> {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The width of the field between the buttons, for the numbers the range holds.
    #[must_use]
    pub fn field_width(mut self, width: f32) -> Self {
        self.field_width = width;
        self
    }

    /// Finishes the widget; every press, key and edit sends `on_input`, which the application gives to
    /// [`SpinBoxState::apply`] with its range and step.
    pub fn build<Msg: 'static>(self, on_input: impl Fn(SpinInput) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let on_input: Arc<dyn Fn(SpinInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let (value, (low, high)) = (self.state.value, (*self.range.start(), *self.range.end()));
        let down = button(self.cx, NodeKey::formatted(format_args!("{}-down", self.key)), "-")
            .secondary()
            .disabled(self.disabled || value <= low)
            .on_press(on_input(SpinInput::Down))
            .map_node(square);
        let up = button(self.cx, NodeKey::formatted(format_args!("{}-up", self.key)), "+")
            .secondary()
            .disabled(self.disabled || value >= high)
            .on_press(on_input(SpinInput::Up))
            .map_node(square);
        let (typed, given, stepped) = (Arc::clone(&on_input), Arc::clone(&on_input), on_input);
        let field_width = self.field_width;
        let look = FieldLook {
            padding: Edges::symmetric(FieldLook::of(self.cx).padding.top, self.cx.space(Space::Xs)),
            ..FieldLook::of(self.cx)
        };
        let inner_width = field_width - look.padding.left - look.padding.right;
        let field = text_input(
            self.cx,
            &format!("{}-field", self.key),
            self.name.clone(),
            self.state.text.clone(),
        )
        .look(look)
        .centered_in(inner_width)
        .disabled(self.disabled)
        .invalid(!self.state.is_valid(&self.range))
        .build()
        .map_node(|mut node| {
            // The step is known only to the application's `SpinBoxState::apply`.
            node.state.limits = Some(Box::new(Limits::new(low as f64, high as f64, 0.0)));
            node.layout.size = Size {
                width: Dimension::Px(field_width),
                height: node.layout.size.height,
            };
            node.layout.min_size.width = Dimension::Auto;
            node.layout.shrink = 0.0;
            node.input_mode = zelazo_ir::InputMode::Digits;
            node
        })
        .on_input(move |text| typed(SpinInput::Text(text)))
        .on_set_value(move |value| given(SpinInput::Set(value.round() as i64)))
        .on_key(move |key, _| match key {
            Key::Up => Some(stepped(SpinInput::Up)),
            Key::Down => Some(stepped(SpinInput::Down)),
            _ => None,
        });
        Element::new(self.key, Role::Group)
            .named(self.name)
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                gap: self.cx.space(Space::Xs),
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .with_children([down, field, up])
    }
}

#[cfg(test)]
#[path = "spin_box_tests.rs"]
mod tests;
