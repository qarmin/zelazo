use std::sync::Arc;

use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Display, FlexDirection, Grid, LayoutStyle, NodeKey, Role, Size, Style, Token, Track,
    tokens::{color, radius},
};
use zelazo_theme::Color;

use crate::{
    color_square::{SHADE_SCALE, from_hsv, hue_strip, shade_square, to_hsv},
    direction::start,
    ext::ElementExt,
    slider::slider,
    style::{boxed, token},
    text_input::text_input,
};

const PREVIEW: f32 = 56.0;
const SWATCH: f32 = 24.0;
const SWATCH_GAP: f32 = 4.0;
const SLIDER_WIDTH: f32 = 200.0;
const CHANNEL_LABEL: f32 = 14.0;
const HEX_CHARS: u32 = 8;

/// A palette to start from: neutrals, then hues around the wheel.
pub const PALETTE: [Color; 16] = [
    Color::rgb(0, 0, 0),
    Color::rgb(85, 85, 85),
    Color::rgb(170, 170, 170),
    Color::rgb(255, 255, 255),
    Color::rgb(229, 57, 53),
    Color::rgb(251, 140, 0),
    Color::rgb(253, 216, 53),
    Color::rgb(124, 179, 66),
    Color::rgb(67, 160, 71),
    Color::rgb(0, 172, 193),
    Color::rgb(30, 136, 229),
    Color::rgb(57, 73, 171),
    Color::rgb(142, 36, 170),
    Color::rgb(216, 27, 96),
    Color::rgb(121, 85, 72),
    Color::rgb(96, 125, 139),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorInput {
    /// A slider moved: channel 0 is red, 1 green, 2 blue.
    Channel(usize, u8),
    /// The hex field changed; it may not be a color yet.
    Hex(String),
    Swatch(Color),
    /// A point of the shade square, in thousandths: saturation across, value up.
    Shade {
        saturation: u16,
        value: u16,
    },
    /// A point of the hue strip, in degrees.
    Hue(u16),
}

/// The color and the text of its hex field, which may hold a half-typed value that is not a color yet. `hue` is
/// kept apart from the color, so a gray or black (which has none) keeps the hue the square shows. A disabled picker
/// looks muted and ignores the pointer and the keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorPickerState {
    pub color: Color,
    pub hex: String,
    pub hue: u16,
    /// The saturation in thousandths kept for a black color, which has none of its own: dragging the marker to the
    /// bottom edge must not throw it to the left one.
    pub saturation: u16,
    pub disabled: bool,
}

impl ColorPickerState {
    pub fn new(color: Color) -> Self {
        Self {
            color,
            hex: color.to_hex(),
            hue: to_hsv(color).0.round() as u16 % 360,
            saturation: (to_hsv(color).1 * SHADE_SCALE).round() as u16,
            disabled: false,
        }
    }

    /// Hue (degrees), saturation and value of the color, with the kept hue for a color that has none. The kept hue and
    /// saturation also stand for a dark or pale color they still give: its channels are too coarse to tell one step of
    /// them from the next, and read back from it the marker would not move.
    pub fn hsv(&self) -> (f32, f32, f32) {
        let (hue, saturation, value) = to_hsv(self.color);
        let kept = (f32::from(self.hue), f32::from(self.saturation) / SHADE_SCALE);
        if same_channels(from_hsv(kept.0, kept.1, value), self.color) {
            return (kept.0, kept.1, value);
        }
        if value == 0.0 {
            (kept.0, kept.1, value)
        } else if saturation == 0.0 {
            (kept.0, saturation, value)
        } else {
            (hue, saturation, value)
        }
    }

    /// Returns whether the color changed.
    pub fn apply(&mut self, input: ColorInput) -> bool {
        let before = self.color;
        match input {
            ColorInput::Channel(channel, value) => {
                let target = match channel {
                    0 => &mut self.color.r,
                    1 => &mut self.color.g,
                    _ => &mut self.color.b,
                };
                *target = value;
                self.hex = self.color.to_hex();
            }
            ColorInput::Hex(text) => {
                if let Some(color) = read_hex(&text) {
                    self.color = color;
                }
                self.hex = text;
            }
            ColorInput::Swatch(color) => {
                self.color = color;
                self.hex = color.to_hex();
            }
            ColorInput::Shade { saturation, value } => {
                self.saturation = saturation;
                let fraction = |part: u16| f32::from(part) / SHADE_SCALE;
                self.color = Color {
                    a: self.color.a,
                    ..from_hsv(f32::from(self.hue), fraction(saturation), fraction(value))
                };
                self.hex = self.color.to_hex();
                return self.color != before;
            }
            ColorInput::Hue(hue) => {
                let (_, saturation, value) = self.hsv();
                self.hue = hue % 360;
                self.color = Color {
                    a: self.color.a,
                    ..from_hsv(f32::from(self.hue), saturation, value)
                };
                self.hex = self.color.to_hex();
                return true;
            }
        }
        let (hue, saturation, value) = to_hsv(self.color);
        if saturation > 0.0 && value > 0.0 {
            self.hue = hue.round() as u16 % 360;
        }
        if value > 0.0 {
            self.saturation = (saturation * SHADE_SCALE).round() as u16;
        }
        self.color != before
    }
}

/// Whether two colors are the same but for the rounding of a channel.
fn same_channels(a: Color, b: Color) -> bool {
    [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
        .into_iter()
        .all(|(a, b)| a.abs_diff(b) <= 1)
}

/// The swatch a key moves to from `color`: the arrows by one across and a row of 8 up and down, Home and End to the
/// first and the last; from a color not in the palette, any of them starts at the first swatch.
fn swatch_key(key: Key, color: Color) -> Option<Color> {
    let last = PALETTE.len() - 1;
    let index = match (PALETTE.iter().position(|swatch| *swatch == color), key) {
        (_, Key::Home) | (None, Key::Left | Key::Right | Key::Up | Key::Down) => 0,
        (_, Key::End) => last,
        (Some(at), Key::Left) => at.saturating_sub(1),
        (Some(at), Key::Right) => (at + 1).min(last),
        (Some(at), Key::Up) => at.checked_sub(8).unwrap_or(at),
        (Some(at), Key::Down) => Some(at + 8).filter(|next| *next <= last).unwrap_or(at),
        _ => return None,
    };
    PALETTE.get(index).copied()
}

const DISABLED_OPACITY: u8 = 40;

/// Pick a color in a shade square and a hue strip, by its channels, its hex code or a swatch of the palette.
pub fn color_picker<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: &str,
    state: &ColorPickerState,
    on_input: impl Fn(ColorInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input: Arc<dyn Fn(ColorInput) -> Msg + Send + Sync> = Arc::new(on_input);
    let color = state.color;
    let preview = Element::container(NodeKey::joined(key, "-preview"))
        .named(color.to_hex())
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(PREVIEW),
                height: Dimension::Px(PREVIEW),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(color.to_hex())),
            border: Some(token(color::BORDER)),
            radius: Some(token(radius::MD)),
            ..Style::default()
        });
    let beside_preview = Dimension::Px(SLIDER_WIDTH - cx.space(Space::Md));
    let hex_input = Arc::clone(&on_input);
    let hex = text_input(cx, &format!("{key}-hex"), "Hex", state.hex.clone())
        .placeholder("#rrggbb")
        .width_chars(HEX_CHARS)
        .disabled(state.disabled)
        .invalid(read_hex(&state.hex).is_none())
        .build()
        .map_node(|mut node| {
            node.layout.max_size.width = beside_preview;
            node
        })
        .on_input(move |text| hex_input(ColorInput::Hex(text)));
    let summary = Element::container(NodeKey::joined(key, "-summary"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Xs),
            min_size: Size {
                width: beside_preview,
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .child(hex)
        .child(Element::text(
            NodeKey::joined(key, "-rgb"),
            format!("rgb({}, {}, {})", color.r, color.g, color.b),
        ));
    let top = Element::container(NodeKey::joined(key, "-top"))
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            gap: cx.space(Space::Md),
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .child(preview)
        .child(summary);
    let channels = [("R", color.r), ("G", color.g), ("B", color.b)]
        .into_iter()
        .enumerate()
        .map(|(channel, (label, value))| {
            let on_channel = Arc::clone(&on_input);
            Element::container(NodeKey::formatted(format_args!("{key}-channel-{channel}")))
                .layout(LayoutStyle {
                    direction: cx.row_direction(),
                    gap: cx.space(Space::Sm),
                    align_items: Align::Center,
                    ..LayoutStyle::default()
                })
                .child(
                    Element::text(NodeKey::formatted(format_args!("{key}-channel-{channel}-label")), label).layout(
                        LayoutStyle {
                            size: Size {
                                width: Dimension::Px(cx.beside_text(CHANNEL_LABEL)),
                                height: Dimension::Auto,
                            },
                            shrink: 0.0,
                            ..LayoutStyle::default()
                        },
                    ),
                )
                .child(
                    slider(
                        format!("{key}-{}", label.to_lowercase()),
                        format!("{name} {label}"),
                        f64::from(value),
                        0.0..=255.0,
                    )
                    .width(SLIDER_WIDTH)
                    .disabled(state.disabled)
                    .on_change(move |value| {
                        on_channel(ColorInput::Channel(channel, value.round().clamp(0.0, 255.0) as u8))
                    }),
                )
                .child(Element::text(
                    NodeKey::formatted(format_args!("{key}-channel-{channel}-value")),
                    value.to_string(),
                ))
        })
        .collect::<Vec<_>>();
    let step = SWATCH + SWATCH_GAP;
    let palette_key = NodeKey::joined(key, "-palette");
    // The swatches do not hear the pointer, the palette does: the one under it is outlined.
    let pointed = (!state.disabled)
        .then(|| cx.pointer_over(palette_key.as_str()))
        .flatten()
        .and_then(|(x, y)| swatch_at(x, y, step));
    let swatches = PALETTE.iter().enumerate().map(|(index, swatch)| {
        let outline = if pointed == Some(index) {
            color::ON_SURFACE
        } else {
            color::BORDER
        };
        Element::container(NodeKey::formatted(format_args!("{key}-swatch-{index}")))
            .named(swatch.to_hex())
            .style(Style {
                fill: Some(Token::new(swatch.to_hex())),
                border: Some(token(outline)),
                radius: Some(token(radius::SM)),
                ..Style::default()
            })
    });
    let on_swatch = Arc::clone(&on_input);
    let on_swatch_key = Arc::clone(&on_input);
    let palette = Element::new(palette_key, Role::Group)
        .named(format!("{name} palette"))
        .layout(LayoutStyle {
            display: Display::Grid,
            grid: Grid {
                columns: vec![Track::Px(SWATCH); 8],
                auto_rows: vec![Track::Px(SWATCH)],
                ..Grid::default()
            }
            .into(),
            gap: SWATCH_GAP,
            ..LayoutStyle::default()
        })
        .on_pointer_down(move |press| {
            let (column, row) = ((press.x / step).floor().max(0.0), (press.y / step).floor().max(0.0));
            let index = (row as usize * 8 + column as usize).min(PALETTE.len() - 1);
            on_swatch(ColorInput::Swatch(PALETTE.get(index).copied().unwrap_or(color)))
        })
        .on_key(move |key, _| swatch_key(key, color).map(|swatch| on_swatch_key(ColorInput::Swatch(swatch))))
        .with_children(swatches);
    Element::container(key)
        .named(name)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Sm),
            padding: zelazo_ir::Edges::all(cx.space(Space::Md)),
            align_items: start(cx),
            ..LayoutStyle::default()
        })
        .state(zelazo_ir::State {
            disabled: state.disabled,
            ..zelazo_ir::State::default()
        })
        .style(boxed(color::SURFACE, Some(color::BORDER), radius::MD))
        .child(top)
        .child(muted_when(
            state.disabled,
            shade_square(
                &format!("{key}-shade"),
                &format!("{name} saturation and value"),
                state.hsv(),
                Arc::clone(&on_input),
            ),
        ))
        .child(muted_when(
            state.disabled,
            hue_strip(
                &format!("{key}-hue"),
                &format!("{name} hue"),
                state.hsv().0,
                Arc::clone(&on_input),
            ),
        ))
        .with_children(channels)
        .child(muted_when(state.disabled, palette))
}

/// The swatch at a point of the palette, if the point is on one and not in a gap.
fn swatch_at(x: f32, y: f32, step: f32) -> Option<usize> {
    let (column, row) = ((x / step).floor(), (y / step).floor());
    let inside = x - column * step < SWATCH && y - row * step < SWATCH;
    let index = row * 8.0 + column;
    (inside && (0.0..8.0).contains(&column) && row >= 0.0 && index < PALETTE.len() as f32).then_some(index as usize)
}

/// The color a hex field's text names, with or without its `#`.
fn read_hex(text: &str) -> Option<Color> {
    let typed = if text.starts_with('#') {
        text.to_owned()
    } else {
        format!("#{text}")
    };
    Color::parse(&typed).ok()
}

/// A disabled part is flagged so the runtime refuses its events, and faded.
fn muted_when<Msg>(disabled: bool, element: Element<Msg>) -> Element<Msg> {
    if !disabled {
        return element;
    }
    element.map_node(|mut node| {
        node.state.disabled = true;
        node.style.effects.opacity = Some(DISABLED_OPACITY);
        node
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_swatches_and_hex_change_the_color_and_a_half_typed_hex_waits() {
        let mut state = ColorPickerState::new(Color::rgb(0, 0, 0));
        assert!(state.apply(ColorInput::Channel(1, 128)));
        assert_eq!((state.color, state.hex.as_str()), (Color::rgb(0, 128, 0), "#008000"));
        assert!(!state.apply(ColorInput::Hex("#12".to_owned())), "not a color yet");
        assert_eq!((state.color, state.hex.as_str()), (Color::rgb(0, 128, 0), "#12"));
        assert!(
            state.apply(ColorInput::Hex("123456".to_owned())),
            "the # may be left out"
        );
        assert_eq!(state.color, Color::rgb(0x12, 0x34, 0x56));
        assert!(state.apply(ColorInput::Swatch(PALETTE[4])));
        assert_eq!(state.hex, "#e53935");
    }

    #[test]
    fn steps_of_hue_and_saturation_go_on_where_the_channels_do_not_tell_them_apart() {
        let mut state = ColorPickerState::new(Color::rgb(6, 4, 4));
        for degree in 1..360 {
            state.apply(ColorInput::Hue(state.hsv().0.round() as u16 + 1));
            assert_eq!(state.hsv().0.round() as u16, degree);
        }
        let start = state.hsv().1;
        for _ in 0..20 {
            let (_, saturation, value) = state.hsv();
            state.apply(ColorInput::Shade {
                saturation: (saturation * SHADE_SCALE).round() as u16 + 10,
                value: (value * SHADE_SCALE).round() as u16,
            });
        }
        assert!((state.hsv().1 - start - 0.2).abs() < 0.001, "{:?}", state.hsv());
        state.color = Color::rgb(0, 0, 250);
        assert_eq!(state.hsv(), (240.0, 1.0, 250.0 / 255.0), "a color set from outside");
    }

    #[test]
    fn a_hex_field_that_names_no_color_shows_itself_invalid() {
        let cx = ViewCx::default();
        let field = |hex: &str| {
            let state = ColorPickerState {
                hex: hex.to_owned(),
                ..ColorPickerState::new(Color::rgb(0, 0, 0))
            };
            let built = color_picker(&cx, "c", "C", &state, |input| input).build();
            built
                .node
                .find(&zelazo_ir::NodeKey::new("c-hex"))
                .map(|node| node.state.invalid)
        };
        assert_eq!(
            (field("#12"), field("123456"), field("#000000")),
            (Some(true), Some(false), Some(false))
        );
    }
}
