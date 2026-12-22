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
const MIN_WIDTH: f32 = 120.0;
const EDGE: f32 = 5.0;
const CORNER: f32 = 14.0;

/// What a window lets the user do; all of it by default, as in egui.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowOptions {
    pub title_bar: bool,
    pub closable: bool,
    pub collapsible: bool,
    pub movable: bool,
    pub resizable: bool,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title_bar: true,
            closable: true,
            collapsible: true,
            movable: true,
            resizable: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FloatingWindow {
    pub key: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    /// Set once the user resized the window; until then it is as tall as its content.
    pub height: Option<f32>,
    pub collapsed: bool,
    pub options: WindowOptions,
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
    /// Shows or hides the body under the title.
    Collapse(String),
    /// A drag of an edge or the corner; `height` is the window's height now, which a window of content height does
    /// not otherwise know.
    Resize {
        key: String,
        dx: f32,
        dy: f32,
        height: f32,
        area: (f32, f32),
    },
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
            height: None,
            collapsed: false,
            options: WindowOptions::default(),
        });
    }

    pub fn set_options(&mut self, key: &str, options: WindowOptions) {
        if let Some(window) = self.windows.iter_mut().find(|window| window.key == key) {
            window.options = options;
        }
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
            WindowInput::Collapse(key) => {
                if let Some(window) = self.windows.iter_mut().find(|window| window.key == key) {
                    window.collapsed = !window.collapsed;
                }
            }
            WindowInput::Resize {
                key,
                dx,
                dy,
                height,
                area,
            } => {
                if let Some(window) = self.windows.iter_mut().find(|window| window.key == key) {
                    window.width = (window.width + dx).clamp(MIN_WIDTH, (area.0 - window.x).max(MIN_WIDTH));
                    let most = (area.1 - window.y).max(TITLE_HEIGHT + MIN_BODY);
                    window.height = Some((window.height.unwrap_or(height) + dy).clamp(TITLE_HEIGHT + MIN_BODY, most));
                }
            }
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
    let options = window.options;
    let card_key = NodeKey::formatted(format_args!("{key}-{id}"));
    let (raised, dragged, closed, card_raised, collapsed) =
        (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let (on_raise, on_drag, on_close, on_card, on_collapse) = (
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
    );
    let drag_by = move |drag: zelazo_app::DragMove| {
        on_drag(WindowInput::Move {
            key: dragged.clone(),
            dx: drag.dx,
            dy: drag.dy,
            area,
        })
    };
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
    let fold = Element::new(NodeKey::formatted(format_args!("{key}-{id}-collapse")), Role::Button)
        .named(format!("Collapse {title}"))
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
        .child(glyph(
            &format!("{key}-{id}-collapse-mark"),
            if window.collapsed {
                Glyph::ChevronRight
            } else {
                Glyph::ChevronDown
            },
            CLOSE_GLYPH,
        ))
        .on_press(on_collapse(WindowInput::Collapse(collapsed)));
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
        .with_children(options.collapsible.then_some(fold))
        .child(label)
        .with_children(options.closable.then_some(close))
        .on_pointer_down(move |_| on_raise(WindowInput::Raise(raised.clone())));
    let bar = if options.movable {
        bar.on_drag(drag_by.clone())
    } else {
        bar
    };
    // The content is a flex item of the scrolling body, so it never gets narrower than what it must show (a field's
    // least width, the longest word) and the body scrolls sideways instead of the content spilling out of the window.
    let content = Element::container(NodeKey::formatted(format_args!("{key}-{id}-content")))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            grow: 1.0,
            shrink: 1.0,
            ..LayoutStyle::default()
        })
        .child(body);
    let body = Element::container(NodeKey::formatted(format_args!("{key}-{id}-body")))
        .layout(LayoutStyle {
            direction: FlexDirection::Row,
            align_items: Align::Start,
            padding: Edges::all(cx.space(Space::Md)),
            overflow_x: Overflow::Scroll,
            overflow_y: Overflow::ScrollHidden,
            min_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(0.0),
            },
            ..LayoutStyle::default()
        })
        .child(content);
    let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::MD);
    style.effects.elevation = Some(token(elevation::HIGH));
    let resize = |suffix: &str, cursor: Cursor, edges: Edges<Option<f32>>, size: Size<Dimension>, along: (f32, f32)| {
        let (resized, on_resize) = (id.clone(), Arc::clone(on_input));
        let height = cx
            .size(card_key.as_str())
            .map_or(TITLE_HEIGHT + MIN_BODY, |laid| laid.height);
        Element::container(NodeKey::formatted(format_args!("{key}-{id}-{suffix}")))
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: edges,
                size,
                ..LayoutStyle::default()
            })
            .cursor(cursor)
            .on_drag(move |drag| {
                on_resize(WindowInput::Resize {
                    key: resized.clone(),
                    dx: drag.dx * along.0,
                    dy: drag.dy * along.1,
                    height,
                    area,
                })
            })
    };
    let handles = (options.resizable && !window.collapsed).then(|| {
        let top = if options.title_bar { TITLE_HEIGHT } else { 0.0 };
        [
            resize(
                "resize-right",
                Cursor::ColResize,
                Edges {
                    top: Some(top),
                    right: Some(0.0),
                    bottom: Some(CORNER),
                    left: None,
                },
                Size {
                    width: Dimension::Px(EDGE),
                    height: Dimension::Auto,
                },
                (1.0, 0.0),
            ),
            resize(
                "resize-bottom",
                Cursor::RowResize,
                Edges {
                    top: None,
                    right: Some(CORNER),
                    bottom: Some(0.0),
                    left: Some(0.0),
                },
                Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(EDGE),
                },
                (0.0, 1.0),
            ),
            resize(
                "resize-corner",
                Cursor::NwseResize,
                Edges {
                    top: None,
                    right: Some(0.0),
                    bottom: Some(0.0),
                    left: None,
                },
                Size {
                    width: Dimension::Px(CORNER),
                    height: Dimension::Px(CORNER),
                },
                (1.0, 1.0),
            ),
        ]
    });
    let height = match window.height {
        Some(height) if !window.collapsed => Dimension::Px(height),
        _ => Dimension::Auto,
    };
    let card = Element::new(card_key.clone(), Role::Group)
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
                height,
            },
            max_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px((area.1 - y).max(TITLE_HEIGHT + MIN_BODY)),
            },
            ..LayoutStyle::default()
        })
        .style(style)
        .with_children(options.title_bar.then_some(bar))
        .with_children((!window.collapsed).then_some(body))
        .with_children(handles.into_iter().flatten())
        .on_pointer_down(move |_| on_card(WindowInput::Raise(card_raised.clone())));
    if options.title_bar || !options.movable {
        card
    } else {
        card.on_drag(drag_by)
    }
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

    #[test]
    fn collapsing_toggles_and_resizing_stays_inside_the_area_and_above_the_minimum() {
        let mut windows = two();
        windows.apply(WindowInput::Collapse("a".to_owned()));
        assert!(windows.get("a").unwrap().collapsed);
        windows.apply(WindowInput::Collapse("a".to_owned()));
        assert!(!windows.get("a").unwrap().collapsed);
        let resize = |dx: f32, dy: f32| WindowInput::Resize {
            key: "a".to_owned(),
            dx,
            dy,
            height: 200.0,
            area: AREA,
        };
        windows.apply(resize(50.0, 50.0));
        let a = windows.get("a").unwrap();
        assert_eq!((a.width, a.height), (350.0, Some(250.0)));
        windows.apply(resize(-5000.0, -5000.0));
        let a = windows.get("a").unwrap();
        assert_eq!((a.width, a.height), (MIN_WIDTH, Some(TITLE_HEIGHT + MIN_BODY)));
        windows.apply(resize(5000.0, 5000.0));
        let a = windows.get("a").unwrap();
        assert_eq!((a.width, a.height), (AREA.0 - a.x, Some(AREA.1 - a.y)));
    }
}
