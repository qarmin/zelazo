use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, NodeKey, Overflow, Position, Role, Size, Style,
    TextOverflow,
    tokens::{color, elevation, radius, typography},
};

use super::state::{
    End, FloatingWindow, FloatingWindows, MIN_BODY, TITLE_HEIGHT, WindowDrag, WindowEdge, WindowInput, WindowOptions,
};
use crate::{
    direction::onward,
    icons::{Glyph, glyph},
    style::{boxed, expanded, px, token},
};

const CLOSE: f32 = 20.0;
const CLOSE_GLYPH: f32 = 14.0;
const EDGE: f32 = 5.0;
const CORNER: f32 = 14.0;
/// Smaller than the corners below, because the buttons of the title stand right beside it.
const TITLE_CORNER: f32 = 8.0;
/// How far an arrow key moves a window or its edge.
const KEY_STEP: f32 = 16.0;

type OnInput<Msg> = Arc<dyn Fn(WindowInput) -> Msg + Send + Sync>;

/// The layer of the windows, `area` big: place it where they float, over what is behind them; a window moved past its
/// edge is cut there. `title` and `content` give each open window's title and body by its key. With the focus on a title
/// bar the arrows move its window, and with Shift the right and bottom edge (those an anchor leaves free).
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
    let windows = state.iter().map(|window| {
        WindowView {
            cx,
            card: format!("{key}-{}", window.key),
            window,
            area,
            title: title(&window.key),
            on_input: &on_input,
        }
        .build(content(&window.key))
    });
    Element::container(key)
        .layout(LayoutStyle {
            size: px(area.0, area.1),
            shrink: 0.0,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .with_children(windows)
}

struct WindowView<'a, Msg> {
    cx: &'a ViewCx,
    /// The key of the window's box, which the keys of its parts begin with.
    card: String,
    window: &'a FloatingWindow,
    area: (f32, f32),
    title: String,
    on_input: &'a OnInput<Msg>,
}

impl<Msg: 'static> WindowView<'_, Msg> {
    fn part(&self, name: &str) -> NodeKey {
        NodeKey::joined(&self.card, name)
    }

    fn build(&self, body: Element<Msg>) -> Element<Msg> {
        let (window, options) = (self.window, self.window.options);
        let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::MD);
        style.effects.elevation = Some(token(elevation::HIGH));
        let height = match window.height {
            Some(height) if !window.collapsed => Dimension::Px(height),
            _ => Dimension::Auto,
        };
        let (inset, room) = self.place();
        let card = Element::new(self.card.as_str(), Role::Group)
            .named(self.title.clone())
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset,
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(window.width),
                    height,
                },
                max_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(room.max(TITLE_HEIGHT + MIN_BODY)),
                },
                ..LayoutStyle::default()
            })
            .style(style)
            .with_children(options.title_bar.then(|| self.title_bar()))
            .with_children((!window.collapsed).then(|| self.body(body)))
            .with_children(self.handles())
            .on_pointer_down(self.raises())
            .keeps_focus();
        if options.title_bar || !self.is_movable() {
            card
        } else {
            card.on_drag(self.moves()).on_drag_cancel(self.takes_back())
        }
    }

    /// Where the window stands in the area, and how much of the area is left for its height.
    fn place(&self) -> (Edges<Option<f32>>, f32) {
        let Some(anchor) = self.window.options.anchor else {
            let (x, y) = self.window.shown_at(self.area);
            let inset = Edges {
                top: Some(y),
                left: Some(x),
                right: None,
                bottom: None,
            };
            return (inset, self.area.1 - y);
        };
        let (across, along) = anchor.margin;
        let (at_right, at_bottom) = (anchor.corner.at_right(), anchor.corner.at_bottom());
        let inset = Edges {
            top: (!at_bottom).then_some(along),
            bottom: at_bottom.then_some(along),
            left: (!at_right).then_some(across),
            right: at_right.then_some(across),
        };
        (inset, self.area.1 - along)
    }

    fn is_movable(&self) -> bool {
        self.window.options.movable && self.window.options.anchor.is_none()
    }

    fn is_resizable(&self) -> bool {
        self.window.options.resizable && !self.window.collapsed
    }

    fn laid_height(&self) -> f32 {
        let laid = self.cx.size(&self.card);
        laid.map_or(TITLE_HEIGHT + MIN_BODY, |laid| laid.height)
    }

    fn raises(&self) -> impl Fn(zelazo_app::PointerPress) -> Msg + Send + Sync + 'static {
        let (key, on_input) = (self.window.key.clone(), Arc::clone(self.on_input));
        move |_| on_input(WindowInput::Raise(key.clone()))
    }

    fn moves(&self) -> impl Fn(zelazo_app::DragMove) -> Msg + Send + Sync + 'static {
        let (key, area, on_input) = (self.window.key.clone(), self.area, Arc::clone(self.on_input));
        move |drag| {
            on_input(WindowInput::Move {
                key: key.clone(),
                step: drag.into(),
                area,
            })
        }
    }

    fn takes_back(&self) -> Msg {
        (self.on_input)(WindowInput::TakeBack(self.window.key.clone()))
    }

    fn title_bar(&self) -> Element<Msg> {
        let options = self.window.options;
        let chevron = if self.window.collapsed {
            onward(self.cx)
        } else {
            Glyph::ChevronDown
        };
        let fold = options
            .collapsible
            .then(|| self.title_button("collapse", "Collapse", chevron, WindowInput::Collapse))
            .map(|fold| fold.state(expanded(!self.window.collapsed)));
        let close = options
            .closable
            .then(|| self.title_button("close", "Close", Glyph::Close, WindowInput::Close));
        let label = Element::text(self.part("-title-text"), self.title.clone())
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
        let bar = Element::new(self.part("-title"), Role::Group)
            .named(self.title.clone())
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                gap: self.cx.space(Space::Xs),
                padding: Edges::symmetric(0.0, self.cx.space(Space::Sm)),
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(TITLE_HEIGHT),
                },
                shrink: 0.0,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .style(boxed(color::SURFACE_VARIANT, None, radius::SM))
            .with_children(fold)
            .child(label)
            .with_children(close)
            .on_pointer_down(self.raises());
        let bar = if self.is_movable() {
            bar.on_drag(self.moves()).on_drag_cancel(self.takes_back())
        } else {
            bar
        };
        if self.is_movable() || self.is_resizable() {
            bar.on_key(self.keys())
        } else {
            bar.keeps_focus()
        }
    }

    /// The arrows on the title bar.
    fn keys(&self) -> impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static {
        let (key, area, on_input) = (self.window.key.clone(), self.area, Arc::clone(self.on_input));
        let (movable, options) = (self.is_movable(), self.window.options);
        let height = self.is_resizable().then(|| self.laid_height());
        move |pressed, modifiers| {
            let (dx, dy) = arrow(pressed)?;
            let key = key.clone();
            let step = WindowDrag {
                dx: dx * KEY_STEP,
                dy: dy * KEY_STEP,
                started: true,
            };
            let input = match height {
                Some(height) if modifiers == Modifiers::SHIFT => WindowInput::Resize {
                    key,
                    edge: edge_along(options, dx != 0.0)?,
                    step,
                    height,
                    area,
                },
                _ if movable && modifiers == Modifiers::NONE => WindowInput::Move { key, step, area },
                _ => return None,
            };
            Some(on_input(input))
        }
    }

    fn title_button(&self, name: &str, verb: &str, mark: Glyph, input: impl Fn(String) -> WindowInput) -> Element<Msg> {
        Element::new(NodeKey::formatted(format_args!("{}-{name}", self.card)), Role::Button)
            .named(format!("{verb} {}", self.title))
            .layout(LayoutStyle {
                size: px(CLOSE, CLOSE),
                shrink: 0.0,
                justify: Justify::Center,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .child(glyph(&format!("{}-{name}-mark", self.card), mark, CLOSE_GLYPH))
            .on_press((self.on_input)(input(self.window.key.clone())))
    }

    fn body(&self, body: Element<Msg>) -> Element<Msg> {
        // The content is a flex item of the scrolling body, so it never gets narrower than what it must show (a field's
        // least width, the longest word) and the body scrolls sideways instead of the content spilling out of the window.
        let content = Element::container(self.part("-content"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                grow: 1.0,
                shrink: 1.0,
                ..LayoutStyle::default()
            })
            .child(body);
        Element::container(self.part("-body"))
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                align_items: Align::Start,
                padding: Edges::all(self.cx.space(Space::Md)),
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::ScrollHidden,
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(0.0),
                },
                ..LayoutStyle::default()
            })
            .child(content)
    }

    /// The edges and corners that resize the window, the corners last, so they win where they overlap an edge.
    fn handles(&self) -> Vec<Element<Msg>> {
        if !self.is_resizable() {
            return Vec::new();
        }
        let height = self.laid_height();
        WindowEdge::ALL
            .iter()
            .filter(|edge| edge.is_free(self.window.options.anchor))
            .map(|edge| self.handle(*edge, height))
            .collect()
    }

    fn handle(&self, edge: WindowEdge, height: f32) -> Element<Msg> {
        let (key, area, on_input) = (self.window.key.clone(), self.area, Arc::clone(self.on_input));
        let (inset, size) = handle_box(edge);
        Element::container(NodeKey::formatted(format_args!("{}-resize-{edge}", self.card)))
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset,
                size,
                ..LayoutStyle::default()
            })
            .cursor(edge.cursor())
            .on_drag(move |drag| {
                on_input(WindowInput::Resize {
                    key: key.clone(),
                    edge,
                    step: drag.into(),
                    height,
                    area,
                })
            })
            .on_drag_cancel(self.takes_back())
            .keeps_focus()
    }
}

/// Which way an arrow key points.
fn arrow(key: Key) -> Option<(f32, f32)> {
    Some(match key {
        Key::Left => (-1.0, 0.0),
        Key::Right => (1.0, 0.0),
        Key::Up => (0.0, -1.0),
        Key::Down => (0.0, 1.0),
        _ => return None,
    })
}

/// The edge the keys move across or along the area: the far one, or the near one where an anchor holds that.
fn edge_along(options: WindowOptions, across: bool) -> Option<WindowEdge> {
    let edges = if across {
        [WindowEdge::Right, WindowEdge::Left]
    } else {
        [WindowEdge::Bottom, WindowEdge::Top]
    };
    edges.into_iter().find(|edge| edge.is_free(options.anchor))
}

/// A strip along the edge, or a square in the corner.
fn handle_box(edge: WindowEdge) -> (Edges<Option<f32>>, Size<Dimension>) {
    let (across, along) = (edge.across(), edge.along());
    let corner = match along {
        Some(End::Near) => TITLE_CORNER,
        _ => CORNER,
    };
    let inset = Edges {
        left: (across != Some(End::Far)).then_some(0.0),
        right: (across != Some(End::Near)).then_some(0.0),
        top: (along != Some(End::Far)).then_some(0.0),
        bottom: (along != Some(End::Near)).then_some(0.0),
    };
    let thickness = |other: Option<End>| Dimension::Px(if other.is_some() { corner } else { EDGE });
    let size = Size {
        width: across.map_or(Dimension::Auto, |_| thickness(along)),
        height: along.map_or(Dimension::Auto, |_| thickness(across)),
    };
    (inset, size)
}
