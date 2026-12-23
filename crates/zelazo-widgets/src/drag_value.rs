//! A number that changes while it is dragged sideways and opens for typing when it is clicked, as egui's `DragValue`
//! and the number fields of Blender and Figma: the compact way to edit many numbers, fractional ones too.

use std::sync::Arc;

use zelazo_app::{DragMove, Element, Key, Modifiers, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, Justify, LayoutStyle, NodeKey, Role, Size, State, Value,
    tokens::{color, radius, typography},
};

use crate::{
    ext::ElementExt,
    number::{NumberInput, NumberSpec, NumberState},
    style::{boxed, token},
    text_input::{FieldLook, text_input},
};

const MIN_WIDTH: f32 = 72.0;

pub struct DragValue<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    state: &'a NumberState,
    spec: &'a NumberSpec,
    disabled: bool,
    min_width: f32,
}

/// A number box: a sideways drag changes `state` by the steps of `spec` (ten times slower with Shift), a click, Enter
/// or typing opens it as a field. Up, Down, Page Up and Page Down step it, Home and End go to the ends of the range.
/// In the open field Enter or leaving it takes the number, Escape keeps the old one.
pub fn drag_value<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    state: &'a NumberState,
    spec: &'a NumberSpec,
) -> DragValue<'a> {
    DragValue {
        cx,
        key,
        name: name.into(),
        state,
        spec,
        disabled: false,
        min_width: MIN_WIDTH,
    }
}

impl DragValue<'_> {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The least width of the box (72 by default); a longer number widens it.
    #[must_use]
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Finishes the widget; every drag, key and edit sends `on_input`, which the application gives to
    /// [`NumberState::apply`] with the same `spec`.
    pub fn build<Msg: 'static>(self, on_input: impl Fn(NumberInput) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let on_input: Arc<dyn Fn(NumberInput) -> Msg + Send + Sync> = Arc::new(on_input);
        match self.state.draft() {
            Some(draft) if !self.disabled => self.field(draft, on_input),
            _ => self.shown(on_input),
        }
    }

    /// The box holds the number with its prefix and suffix whole; an open field is no narrower, so nothing moves.
    fn least_width(&self) -> f32 {
        let padding = self.padding();
        let text = self
            .cx
            .caret_offsets(&self.spec.text(self.state.value), typography::BODY)
            .and_then(|offsets| offsets.last().copied())
            .unwrap_or(0.0);
        self.min_width.max(text + padding.left + padding.right)
    }

    fn padding(&self) -> Edges<f32> {
        Edges::symmetric(self.cx.controls().padding_y, self.cx.space(Space::Sm))
    }

    fn shown<Msg: 'static>(&self, on_input: Arc<dyn Fn(NumberInput) -> Msg + Send + Sync>) -> Element<Msg> {
        let (dragged, dropped, clicked) = (Arc::clone(&on_input), Arc::clone(&on_input), Arc::clone(&on_input));
        let given = Arc::clone(&on_input);
        let text = self.spec.text(self.state.value);
        let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::SM);
        style.foreground = self.disabled.then(|| token(color::ON_SURFACE_MUTED));
        Element::new(self.key, Role::SpinButton)
            .named(self.name.clone())
            .state(State {
                disabled: self.disabled,
                value: Some(Value::Number(self.state.value)),
                limits: Some(Box::new(self.spec.limits())),
                ..State::default()
            })
            .layout(LayoutStyle {
                padding: self.padding(),
                min_size: Size {
                    width: Dimension::Px(self.least_width()),
                    height: Dimension::Px(self.cx.controls().height),
                },
                align_items: Align::Center,
                justify: Justify::Center,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .cursor(Cursor::EwResize)
            .on_drag(move |drag: DragMove| {
                dragged(NumberInput::Drag {
                    dx: drag.dx,
                    started: drag.started,
                    fine: drag.held.shift,
                })
            })
            .on_drop(move |_| dropped(NumberInput::Drop))
            .on_press(clicked(NumberInput::Edit))
            .on_set_value(move |value| given(NumberInput::Set(value)))
            .on_key(move |key, modifiers| shown_key(key, modifiers).map(&*on_input))
            .child(
                Element::text(NodeKey::joined(self.key, "-text"), text).layout(LayoutStyle {
                    shrink: 0.0,
                    ..LayoutStyle::default()
                }),
            )
    }

    fn field<Msg: 'static>(
        &self,
        draft: &str,
        on_input: Arc<dyn Fn(NumberInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        if self.state.opened_selected() {
            self.cx.select_on_show(self.key);
        }
        let look = FieldLook {
            padding: self.padding(),
            ..FieldLook::of(self.cx)
        };
        let least = self.least_width();
        // A column stretches the box, and the number stays in its middle.
        let width = self.cx.size(self.key).map_or(least, |size| size.width).max(least);
        let inner = width - look.padding.left - look.padding.right;
        let (typed, left) = (Arc::clone(&on_input), Arc::clone(&on_input));
        let (submitted, given) = (Arc::clone(&on_input), Arc::clone(&on_input));
        text_input(self.cx, self.key, self.name.clone(), draft)
            .look(look)
            .centered_in(inner)
            .invalid(self.spec.read(draft).is_none())
            .build()
            .map_node(|mut node| {
                node.layout.min_size.width = Dimension::Px(least);
                node.layout.shrink = 0.0;
                node.input_mode = zelazo_ir::InputMode::Digits;
                node.state.limits = Some(Box::new(self.spec.limits()));
                node
            })
            .on_input(move |text| typed(NumberInput::Text(text)))
            .on_submit(move |_| submitted(NumberInput::Commit))
            .on_blur(left(NumberInput::Commit))
            .on_set_value(move |value| given(NumberInput::Set(value)))
            .on_key(move |key, _| field_key(key).map(&*on_input))
    }
}

/// The keys that step a number whether it is open or not.
fn step_key(key: Key) -> Option<NumberInput> {
    Some(match key {
        Key::Up => NumberInput::Step(1),
        Key::Down => NumberInput::Step(-1),
        Key::PageUp => NumberInput::PAGE_UP,
        Key::PageDown => NumberInput::PAGE_DOWN,
        _ => return None,
    })
}

fn shown_key(key: Key, modifiers: Modifiers) -> Option<NumberInput> {
    match key {
        Key::Home => Some(NumberInput::End(false)),
        Key::End => Some(NumberInput::End(true)),
        Key::Char(character) if !modifiers.ctrl && !modifiers.is_command() && starts_number(character) => {
            Some(NumberInput::Type(character))
        }
        _ => step_key(key),
    }
}

fn field_key(key: Key) -> Option<NumberInput> {
    match key {
        Key::Escape => Some(NumberInput::Cancel),
        _ => step_key(key),
    }
}

fn starts_number(character: char) -> bool {
    character.is_ascii_digit() || matches!(character, '-' | '+' | '.' | ',')
}

#[cfg(test)]
#[path = "drag_value_tests.rs"]
mod tests;
