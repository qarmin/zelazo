//! Windows that float inside the page: each has a title bar to drag it by and a close button, the one pressed last is on
//! top, and they open one below and to the right of the other. The application keeps [`FloatingWindows`] and turns
//! [`WindowInput`] into it; what a window shows is its own.

use std::sync::Arc;

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, FlexDirection, Justify, LayoutStyle, NodeKey, Overflow, Position, Role, Size,
    Style, TextOverflow,
    tokens::{color, elevation, radius, typography},
};

use crate::{
    icons::{Glyph, glyph},
    style::{boxed, token},
};

/// Where the first window opens, and how far each next one is from the one before.
const FIRST_AT: (f32, f32) = (24.0, 20.0);
const CASCADE: f32 = 28.0;
/// How many windows a cascade holds before it starts again at the corner.
const CASCADE_STEPS: usize = 8;
pub const TITLE_HEIGHT: f32 = 30.0;
const CLOSE: f32 = 20.0;
const CLOSE_GLYPH: f32 = 14.0;
/// How much of a window stays inside the area when it is dragged out of it: enough to take hold of its title.
const KEPT: f32 = 48.0;
/// The room a window leaves below its title for the part of the area it does not reach.
const MIN_BODY: f32 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct FloatingWindow {
    pub key: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
}

/// What a window's title bar and close button ask for; `area` is the size of the place the windows float in.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowInput {
    Move {
        key: String,
        dx: f32,
        dy: f32,
        area: (f32, f32),
    },
    Raise(String),
    Close(String),
}

/// The open windows, the one on top last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FloatingWindows {
    windows: Vec<FloatingWindow>,
}

fn cascade_at(index: usize) -> (f32, f32) {
    let step = (index % CASCADE_STEPS) as f32 * CASCADE;
    (FIRST_AT.0 + step, FIRST_AT.1 + step)
}

impl FloatingWindows {
    pub fn contains(&self, key: &str) -> bool {
        self.windows.iter().any(|window| window.key == key)
    }

    pub fn get(&self, key: &str) -> Option<&FloatingWindow> {
        self.windows.iter().find(|window| window.key == key)
    }

    /// The keys, from the bottom to the top.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.windows.iter().map(|window| window.key.as_str())
    }

    /// Opens `key` `width` wide on top of the others, or raises it where it is.
    pub fn open(&mut self, key: &str, width: f32) {
        if self.contains(key) {
            return self.raise(key);
        }
        let (x, y) = cascade_at(self.windows.len());
        self.windows.push(FloatingWindow {
            key: key.to_owned(),
            x,
            y,
            width,
        });
    }

    pub fn close(&mut self, key: &str) {
        self.windows.retain(|window| window.key != key);
    }

    pub fn raise(&mut self, key: &str) {
        if let Some(index) = self.windows.iter().position(|window| window.key == key) {
            let window = self.windows.remove(index);
            self.windows.push(window);
        }
    }

    /// Puts every window back in the cascade, in the order they are stacked.
    pub fn organize(&mut self) {
        for (index, window) in self.windows.iter_mut().enumerate() {
            (window.x, window.y) = cascade_at(index);
        }
    }

    pub fn apply(&mut self, input: WindowInput) {
        match input {
            WindowInput::Raise(key) => self.raise(&key),
            WindowInput::Close(key) => self.close(&key),
            WindowInput::Move { key, dx, dy, area } => {
                if let Some(window) = self.windows.iter_mut().find(|window| window.key == key) {
                    let (x, y) = clamped(window.x + dx, window.y + dy, window.width, area);
                    (window.x, window.y) = (x, y);
                }
            }
        }
    }
}

fn clamped(x: f32, y: f32, width: f32, (area_width, area_height): (f32, f32)) -> (f32, f32) {
    (
        x.clamp(KEPT - width, (area_width - KEPT).max(KEPT - width)),
        y.clamp(0.0, (area_height - TITLE_HEIGHT).max(0.0)),
    )
}

type OnInput<Msg> = Arc<dyn Fn(WindowInput) -> Msg + Send + Sync>;

/// The layer of the windows, `area` big: place it where they float, over what is behind them. `title` and `content`
/// give each open window's title and body by its key.
pub fn floating_windows<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    state: &FloatingWindows,
    area: (f32, f32),
    title: impl Fn(&str) -> String,
    content: impl Fn(&str) -> Element<Msg>,
    on_input: impl Fn(WindowInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input: OnInput<Msg> = Arc::new(on_input);
    let windows = state.windows.iter().map(|window| {
        let (x, y) = clamped(window.x, window.y, window.width, area);
        window_view(
            cx,
            key,
            window,
            (x, y),
            area,
            &title(&window.key),
            content(&window.key),
            &on_input,
        )
    });
    Element::container(key)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(area.0),
                height: Dimension::Px(area.1),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(windows)
}

#[expect(clippy::too_many_arguments, reason = "one window's parts, built in one place")]
fn window_view<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    window: &FloatingWindow,
    (x, y): (f32, f32),
    area: (f32, f32),
    title: &str,
    body: Element<Msg>,
    on_input: &OnInput<Msg>,
) -> Element<Msg> {
    let id = &window.key;
    let (raised, dragged, closed, card_raised) = (id.clone(), id.clone(), id.clone(), id.clone());
    let (on_raise, on_drag, on_close, on_card) = (
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
    );
    let close = Element::new(NodeKey::formatted(format_args!("{key}-{id}-close")), Role::Button)
        .named(format!("Close {title}"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(CLOSE),
                height: Dimension::Px(CLOSE),
            },
            shrink: 0.0,
            justify: Justify::Center,
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .child(glyph(&format!("{key}-{id}-close-mark"), Glyph::Close, CLOSE_GLYPH))
        .on_press(on_close(WindowInput::Close(closed)));
    let label = Element::text(
        NodeKey::formatted(format_args!("{key}-{id}-title-text")),
        title.to_owned(),
    )
    .layout(LayoutStyle {
        grow: 1.0,
        min_size: Size {
            width: Dimension::Px(0.0),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    })
    .style(
        Style {
            typography: Some(token(typography::BODY)),
            ..Style::default()
        }
        .text_overflow(TextOverflow::Ellipsis),
    );
    let bar = Element::new(NodeKey::formatted(format_args!("{key}-{id}-title")), Role::Group)
        .named(title.to_owned())
        .layout(LayoutStyle {
            gap: cx.space(Space::Xs),
            padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(TITLE_HEIGHT),
            },
            shrink: 0.0,
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .style(boxed(color::SURFACE_VARIANT, None, radius::SM))
        .cursor(Cursor::Move)
        .child(label)
        .child(close)
        .on_pointer_down(move |_| on_raise(WindowInput::Raise(raised.clone())))
        .on_drag(move |drag| {
            on_drag(WindowInput::Move {
                key: dragged.clone(),
                dx: drag.dx,
                dy: drag.dy,
                area,
            })
        });
    let body = Element::container(NodeKey::formatted(format_args!("{key}-{id}-body")))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(cx.space(Space::Md)),
            overflow_y: Overflow::ScrollHidden,
            min_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(0.0),
            },
            ..LayoutStyle::default()
        })
        .child(body);
    let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::MD);
    style.effects.elevation = Some(token(elevation::HIGH));
    Element::new(NodeKey::formatted(format_args!("{key}-{id}")), Role::Group)
        .named(title.to_owned())
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(y),
                left: Some(x),
                right: None,
                bottom: None,
            },
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(window.width),
                height: Dimension::Auto,
            },
            max_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px((area.1 - y).max(TITLE_HEIGHT + MIN_BODY)),
            },
            ..LayoutStyle::default()
        })
        .style(style)
        .child(bar)
        .child(body)
        .on_pointer_down(move |_| on_card(WindowInput::Raise(card_raised.clone())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: (f32, f32) = (800.0, 600.0);

    fn two() -> FloatingWindows {
        let mut windows = FloatingWindows::default();
        windows.open("a", 300.0);
        windows.open("b", 300.0);
        windows
    }

    #[test]
    fn windows_open_one_below_and_right_of_the_other() {
        let windows = two();
        let (a, b) = (windows.get("a").unwrap(), windows.get("b").unwrap());
        assert_eq!((b.x - a.x, b.y - a.y), (CASCADE, CASCADE));
    }

    #[test]
    fn a_pressed_window_goes_on_top_and_an_open_one_is_raised_not_doubled() {
        let mut windows = two();
        windows.apply(WindowInput::Raise("a".to_owned()));
        assert_eq!(windows.keys().collect::<Vec<_>>(), ["b", "a"]);
        windows.open("b", 300.0);
        assert_eq!(windows.keys().collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn a_dragged_window_keeps_its_title_inside_the_area() {
        let mut windows = two();
        windows.apply(WindowInput::Move {
            key: "a".to_owned(),
            dx: 5000.0,
            dy: -5000.0,
            area: AREA,
        });
        let a = windows.get("a").unwrap();
        assert_eq!((a.x, a.y), (AREA.0 - KEPT, 0.0));
    }

    #[test]
    fn organize_puts_the_windows_back_in_the_cascade_in_their_stacking_order() {
        let mut windows = two();
        windows.apply(WindowInput::Move {
            key: "a".to_owned(),
            dx: 100.0,
            dy: 100.0,
            area: AREA,
        });
        windows.organize();
        assert_eq!(windows.get("a").map(|w| (w.x, w.y)), Some(cascade_at(0)));
        assert_eq!(windows.get("b").map(|w| (w.x, w.y)), Some(cascade_at(1)));
    }

    #[test]
    fn closing_removes_the_window() {
        let mut windows = two();
        windows.apply(WindowInput::Close("a".to_owned()));
        assert!(!windows.contains("a") && windows.contains("b"));
    }
}
