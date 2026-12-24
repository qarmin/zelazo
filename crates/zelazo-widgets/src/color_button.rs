//! A small button in the chosen color that opens a [`color_picker`] over the content below: the picker of a form or a
//! settings row, where the whole one would take most of the page.

use std::sync::Arc;

use zelazo_app::{Element, Key, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, Layer, LayoutStyle, NodeKey, Overflow, Role, Size, State, Style, Token, Value,
    tokens::{color, elevation, motion, radius},
};
use zelazo_theme::Color;

use crate::{
    color_picker::{ColorInput, ColorPickerState, color_picker},
    direction::under,
    style::{boxed, token},
};

const WIDTH: f32 = 48.0;
/// Between the border of the button and the color in it.
const RIM: f32 = 4.0;
const POPUP_GAP: f32 = 4.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorButtonInput {
    /// The button was pressed: open a closed picker, close an open one.
    Toggle,
    /// Escape, or a press outside the button and its picker.
    Close,
    Picker(ColorInput),
}

/// The color with what its picker shows, and whether the picker is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorButtonState {
    pub picker: ColorPickerState,
    pub open: bool,
}

impl ColorButtonState {
    pub fn new(color: Color) -> Self {
        Self {
            picker: ColorPickerState::new(color),
            open: false,
        }
    }

    pub fn color(&self) -> Color {
        self.picker.color
    }

    /// Returns whether the color changed. Closing drops a half-typed hex code.
    pub fn apply(&mut self, input: ColorButtonInput) -> bool {
        match input {
            ColorButtonInput::Toggle => self.open = !self.open,
            ColorButtonInput::Close => self.open = false,
            ColorButtonInput::Picker(input) => return self.picker.apply(input),
        }
        if !self.open {
            self.picker.hex = self.picker.color.to_hex();
        }
        false
    }
}

/// A button (`<key>-button`) filled with the color; pressing it opens the picker (`<key>-picker`), which stays open
/// while colors are tried. Escape closes it and gives the focus back to the button, a press anywhere outside only
/// closes it. A disabled picker makes a disabled button, which never opens.
pub fn color_button<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: &str,
    state: &ColorButtonState,
    on_input: impl Fn(ColorButtonInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input: Arc<dyn Fn(ColorButtonInput) -> Msg + Send + Sync> = Arc::new(on_input);
    let disabled = state.picker.disabled;
    let open = state.open && !disabled;
    let button_key = NodeKey::joined(key, "-button");
    let picker_key = format!("{key}-picker");
    if !open && holds_focus(cx, &picker_key) {
        cx.focus_on_show(button_key.as_str());
    }
    let button = Element::new(button_key, Role::Button)
        .named(name)
        .state(State {
            expanded: Some(open),
            value: Some(Value::Text(state.color().to_hex())),
            disabled,
            ..State::default()
        })
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(WIDTH),
                height: Dimension::Px(cx.controls().height),
            },
            padding: Edges::all(RIM),
            align_items: Align::Stretch,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(boxed(
            if disabled {
                color::SURFACE_VARIANT
            } else {
                color::SURFACE
            },
            Some(color::BORDER),
            radius::SM,
        ))
        .on_press(on_input(ColorButtonInput::Toggle))
        .child(
            Element::container(NodeKey::joined(key, "-color"))
                .layout(LayoutStyle {
                    grow: 1.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(Token::new(state.color().to_hex())),
                    radius: Some(token(radius::SM)),
                    ..Style::default()
                }),
        );
    let root = Element::container(key)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(button);
    if !open {
        return root;
    }
    let (on_picker, on_escape) = (Arc::clone(&on_input), Arc::clone(&on_input));
    let picker = color_picker(cx, &picker_key, name, &state.picker, move |input| {
        on_picker(ColorButtonInput::Picker(input))
    })
    .layer(Layer::Popup)
    // Under the button, or over it where the window leaves more room there; cut to the room, it scrolls.
    .anchored(under(cx, POPUP_GAP).fit())
    .map_node(|mut node| {
        node.layout.overflow_y = Overflow::Scroll;
        node.style.effects.elevation = Some(token(elevation::HIGH));
        node.style.effects.motion = Some(token(motion::QUICK));
        node
    });
    root.child(picker)
        .on_press_outside(on_input(ColorButtonInput::Close))
        .on_key(move |key, _| (key == Key::Escape).then(|| on_escape(ColorButtonInput::Close)))
}

/// Whether the focus was inside the picker in the last frame: a part of it, or the picker scrolled by the keys.
fn holds_focus(cx: &ViewCx, picker: &str) -> bool {
    cx.focused()
        .and_then(|focus| focus.key.strip_prefix(picker))
        .is_some_and(|part| part.is_empty() || part.starts_with('-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_tried_while_the_picker_is_open_and_closing_drops_a_half_typed_code() {
        let mut state = ColorButtonState::new(Color::rgb(1, 2, 3));
        assert!(!state.apply(ColorButtonInput::Toggle));
        let green = Color::rgb(0, 128, 0);
        assert!(state.apply(ColorButtonInput::Picker(ColorInput::Swatch(green))));
        assert!(!state.apply(ColorButtonInput::Picker(ColorInput::Hex("#12".to_owned()))));
        assert_eq!((state.open, state.color()), (true, green));
        assert!(!state.apply(ColorButtonInput::Close));
        assert_eq!((state.open, state.picker.hex.as_str()), (false, "#008000"));
    }

    #[test]
    fn a_disabled_button_says_so_and_never_shows_its_picker() {
        let mut state = ColorButtonState::new(Color::rgb(1, 2, 3));
        state.open = true;
        state.picker.disabled = true;
        let node = color_button(&ViewCx::default(), "c", "C", &state, |input| input)
            .build()
            .node;
        let button = node.find(&NodeKey::new("c-button"));
        assert!(button.is_some_and(|node| node.state.disabled && node.state.expanded == Some(false)));
        assert!(node.find(&NodeKey::new("c-picker")).is_none());
    }
}
