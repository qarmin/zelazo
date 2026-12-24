//! The hue, saturation and value parts of the color picker: a square of saturation across and value down for the
//! current hue (two gradients over each other), and a strip of every hue under it (one gradient of seven stops).

use std::sync::Arc;

use zelazo_app::{Element, Key};
use zelazo_ir::{
    Dimension, Edges, LayoutStyle, NodeKey, Overflow, PanAxis, Position, Role, Size, State, Style, Token, Value,
    tokens::radius,
};
use zelazo_theme::Color;

use crate::{color_picker::ColorInput, style::token};

pub const SQUARE_WIDTH: f32 = 240.0;
pub const SQUARE_HEIGHT: f32 = 140.0;
pub const HUE_HEIGHT: f32 = 14.0;
const MARKER: f32 = 12.0;
/// Thousandths: what a saturation or value of 1 is in [`ColorInput::Shade`].
pub const SHADE_SCALE: f32 = 1000.0;
/// The colors at every sixth of the hue circle, which the strip shades between.
const HUE_STOPS: [&str; 7] = [
    "#ff0000", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff", "#ff0000",
];

/// Hue in degrees (0 to 360), saturation and value from 0 to 1. A gray has no hue: 0.
pub fn to_hsv(color: Color) -> (f32, f32, f32) {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| f32::from(channel) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if r >= g && r >= b {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if g >= b {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue, saturation, max)
}

pub fn from_hsv(hue: f32, saturation: f32, value: f32) -> Color {
    let (saturation, value) = (saturation.clamp(0.0, 1.0), value.clamp(0.0, 1.0));
    let chroma = value * saturation;
    let sector = hue.rem_euclid(360.0) / 60.0;
    let second = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let channel = |part: f32| ((part + value - chroma) * 255.0).round() as u8;
    Color::rgb(channel(r), channel(g), channel(b))
}

fn fill_parent(left: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(0.0),
            left: Some(left),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

fn marker<Msg>(key: NodeKey, left: f32, top: f32, width: f32, height: f32) -> Element<Msg> {
    let mut layout = fill_parent(left, width, height);
    layout.inset.top = Some(top);
    Element::container(key).layout(layout).style(Style {
        border: Some(Token::new("#ffffff")),
        radius: Some(token(radius::FULL)),
        ..Style::default()
    })
}

fn shade_at(x: f32, y: f32) -> ColorInput {
    let fraction = |at: f32, size: f32| ((at / size).clamp(0.0, 1.0) * SHADE_SCALE).round() as u16;
    ColorInput::Shade {
        saturation: fraction(x, SQUARE_WIDTH),
        value: SHADE_SCALE as u16 - fraction(y, SQUARE_HEIGHT),
    }
}

/// Saturation across, value down, for `hue`; press, drag or the arrow keys (one percent a step) pick a shade.
pub fn shade_square<Msg: 'static>(
    key: &str,
    name: &str,
    (hue, saturation, value): (f32, f32, f32),
    on_input: Arc<dyn Fn(ColorInput) -> Msg + Send + Sync>,
) -> Element<Msg> {
    let pure = from_hsv(hue, 1.0, 1.0).to_hex();
    let (on_down, on_drag, on_key) = (Arc::clone(&on_input), Arc::clone(&on_input), on_input);
    let (x, y) = (saturation * SQUARE_WIDTH, (1.0 - value) * SQUARE_HEIGHT);
    let layer = |part: &str, from: &str, to: &str, vertical: bool| {
        Element::gradient(NodeKey::formatted(format_args!("{key}-{part}")), from, to, vertical)
            .layout(fill_parent(0.0, SQUARE_WIDTH, SQUARE_HEIGHT))
            .style(Style {
                radius: Some(token(radius::SM)),
                ..Style::default()
            })
    };
    Element::new(key, Role::Slider)
        .named(name)
        .state(State {
            value: Some(Value::Text(format!(
                "saturation {:.0}%, value {:.0}%",
                saturation * 100.0,
                value * 100.0
            ))),
            ..State::default()
        })
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(SQUARE_WIDTH),
                height: Dimension::Px(SQUARE_HEIGHT),
            },
            shrink: 0.0,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .on_pointer_down(move |press| on_down(shade_at(press.x, press.y)))
        .on_drag(move |drag| on_drag(shade_at(drag.x, drag.y)))
        .on_key(move |key, _| {
            let (dx, dy) = match key {
                Key::Left => (-1.0, 0.0),
                Key::Right => (1.0, 0.0),
                Key::Up => (0.0, -1.0),
                Key::Down => (0.0, 1.0),
                _ => return None,
            };
            Some(on_key(shade_at(
                x + dx * SQUARE_WIDTH / 100.0,
                y + dy * SQUARE_HEIGHT / 100.0,
            )))
        })
        .child(layer("hue", "#ffffff", &pure, false))
        .child(layer("dark", "#00000000", "#000000", true))
        .child(marker(
            NodeKey::joined(key, "-marker"),
            x.clamp(MARKER / 2.0, SQUARE_WIDTH - MARKER / 2.0) - MARKER / 2.0,
            y.clamp(MARKER / 2.0, SQUARE_HEIGHT - MARKER / 2.0) - MARKER / 2.0,
            MARKER,
            MARKER,
        ))
}

/// Every hue left to right; press, drag or the arrow keys (one degree a step, ten with `PageUp` and `PageDown`) pick one.
pub fn hue_strip<Msg: 'static>(
    key: &str,
    name: &str,
    hue: f32,
    on_input: Arc<dyn Fn(ColorInput) -> Msg + Send + Sync>,
) -> Element<Msg> {
    // Not 360 at the right end, which is 0 again: the marker would jump to the left one.
    let at = |x: f32| ColorInput::Hue(((x / SQUARE_WIDTH).clamp(0.0, 1.0) * 360.0).round().min(359.0) as u16);
    let (on_down, on_drag, on_set, on_key) = (
        Arc::clone(&on_input),
        Arc::clone(&on_input),
        Arc::clone(&on_input),
        on_input,
    );
    let colors = Element::gradient_through(
        NodeKey::joined(key, "-colors"),
        HUE_STOPS.iter().map(|stop| Token::new(*stop)).collect(),
        0.0,
    )
    .layout(fill_parent(0.0, SQUARE_WIDTH, HUE_HEIGHT))
    .style(Style {
        radius: Some(token(radius::SM)),
        ..Style::default()
    });
    Element::new(key, Role::Slider)
        .named(name)
        .state(State {
            value: Some(Value::Number(f64::from(hue.round()))),
            ..State::default()
        })
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(SQUARE_WIDTH),
                height: Dimension::Px(HUE_HEIGHT),
            },
            shrink: 0.0,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .drags_along(PanAxis::Horizontal)
        .on_pointer_down(move |press| on_down(at(press.x)))
        .on_drag(move |drag| on_drag(at(drag.slowed.0)))
        .on_set_value(move |hue| on_set(ColorInput::Hue(hue.round().clamp(0.0, 359.0) as u16)))
        .on_key(move |key, _| {
            let step = match key {
                Key::Left | Key::Down => -1.0,
                Key::Right | Key::Up => 1.0,
                Key::PageDown => -10.0,
                Key::PageUp => 10.0,
                _ => return None,
            };
            Some(on_key(ColorInput::Hue(
                (hue + step).rem_euclid(360.0).round() as u16 % 360,
            )))
        })
        .child(colors)
        .child(marker(
            NodeKey::joined(key, "-marker"),
            (hue / 360.0 * SQUARE_WIDTH - 2.0).clamp(0.0, SQUARE_WIDTH - 4.0),
            0.0,
            4.0,
            HUE_HEIGHT,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips_through_rgb() {
        for color in [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 229, 255),
            Color::rgb(124, 179, 66),
            Color::rgb(142, 36, 170),
            Color::rgb(128, 128, 128),
            Color::rgb(0, 0, 0),
        ] {
            let (h, s, v) = to_hsv(color);
            assert_eq!(from_hsv(h, s, v), color, "{color:?} as {h} {s} {v}");
        }
        assert_eq!(to_hsv(Color::rgb(0, 255, 0)), (120.0, 1.0, 1.0));
        assert_eq!(from_hsv(360.0, 1.0, 1.0), Color::rgb(255, 0, 0));
    }
}
