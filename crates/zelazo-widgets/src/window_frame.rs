//! The title bar and borders of the main window, drawn by the application where the system draws none (a Wayland
//! compositor without server-side decorations, such as GNOME's): the title, minimize, maximize and close buttons,
//! moving by the title bar, maximizing by a double press on it, the window manager's menu on a secondary press, and
//! resizing by the edges and corners.

use std::sync::Arc;

use zelazo_app::{Element, FRAME_BODY_KEY, ResizeEdge, ViewCx, WindowRequest};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, FlexDirection, Justify, LayoutStyle, NodeKey, Overflow, Position, Role, Size,
    Style, TextAlign, TextOverflow,
    tokens::{color, typography},
};

use crate::{
    icons::{Glyph, glyph},
    style::{colored, token},
};

pub const FRAME_TITLE_HEIGHT: f32 = 34.0;
const BUTTON: f32 = 26.0;
const BUTTON_GLYPH: f32 = 14.0;
/// The strip along an edge that resizes the window, and the square of a corner.
const EDGE: f32 = 5.0;
const CORNER: f32 = 14.0;
const KEY: &str = "window-frame";

/// What a press on the frame asks for: an operation of the window manager (`Task::window`), or closing the window,
/// which the application decides (`Task::quit`, or a question about unsaved work first).
#[derive(Clone, Debug, PartialEq)]
pub enum FrameInput {
    Window(WindowRequest),
    Close,
}

type OnInput<Msg> = Arc<dyn Fn(FrameInput) -> Msg + Send + Sync>;

/// `content` inside a title bar showing `title` and borders, when the window needs decorations of the application
/// (`ViewCx::window_frame`); otherwise `content` as it is, so a view calls this whatever the desktop.
/// Either way `content` fills the window. As the frame of a system, this one takes no keyboard focus: Tab stays in the
/// content, and a press on the frame leaves the focus there.
pub fn window_frame<Msg: 'static>(
    cx: &ViewCx,
    title: &str,
    content: Element<Msg>,
    on_input: impl Fn(FrameInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let frame = cx.window();
    if !frame.own_decorations {
        return content;
    }
    let on_input: OnInput<Msg> = Arc::new(on_input);
    let body = Element::container(FRAME_BODY_KEY)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            grow: 1.0,
            min_size: Size {
                width: Dimension::Px(0.0),
                height: Dimension::Px(0.0),
            },
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .child(content.map_node(|mut node| {
            fill_window(&mut node.layout);
            node
        }));
    let style = if frame.maximized {
        Style::default()
    } else {
        Style {
            border: Some(token(color::BORDER)),
            ..Style::default()
        }
    };
    Element::new(KEY, Role::Group)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            ..LayoutStyle::default()
        })
        .style(style)
        .child(title_bar(cx, title, frame.maximized, &on_input))
        .child(body)
        .with_children(
            (!frame.maximized)
                .then(|| ResizeEdge::ALL.map(|edge| resize_handle(edge, &on_input)))
                .into_iter()
                .flatten(),
        )
}

/// The root of a window without a frame is as high as the window; in the frame it is as high as what the frame leaves.
fn fill_window(content: &mut LayoutStyle) {
    if content.size.height == Dimension::Auto && content.position == Position::Relative {
        content.grow = content.grow.max(1.0);
        if content.min_size.height == Dimension::Auto {
            content.min_size.height = Dimension::Px(0.0);
        }
    }
}

fn title_bar<Msg: 'static>(cx: &ViewCx, title: &str, maximized: bool, on_input: &OnInput<Msg>) -> Element<Msg> {
    let label = Element::text(format!("{KEY}-title-text"), title.to_owned())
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
                typography: Some(token(typography::STRONG)),
                ..Style::default()
            }
            .text_overflow(TextOverflow::Ellipsis)
            .text_align(TextAlign::Center),
        );
    let (on_drag, on_double, on_menu) = (Arc::clone(on_input), Arc::clone(on_input), Arc::clone(on_input));
    let (maximize_glyph, maximize_name) = if maximized {
        (Glyph::Restore, "Restore")
    } else {
        (Glyph::Maximize, "Maximize")
    };
    // As wide as the buttons on the right, so the title stays in the middle of the window.
    let balance = Element::container(format!("{KEY}-balance")).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(BUTTON * 3.0),
            height: Dimension::Px(BUTTON),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    });
    Element::new(format!("{KEY}-title"), Role::Group)
        .named(title.to_owned())
        .layout(LayoutStyle {
            padding: Edges::symmetric(0.0, 4.0),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(cx.line_box(FRAME_TITLE_HEIGHT)),
            },
            shrink: 0.0,
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .style(colored(Some(color::SURFACE_VARIANT), None))
        .keeps_focus()
        .child(balance)
        .child(label)
        .child(button(
            "minimize",
            "Minimize",
            Glyph::Minimize,
            on_input(FrameInput::Window(WindowRequest::Minimize)),
        ))
        .child(button(
            "maximize",
            maximize_name,
            maximize_glyph,
            on_input(FrameInput::Window(WindowRequest::ToggleMaximize)),
        ))
        .child(button("close", "Close", Glyph::Close, on_input(FrameInput::Close)))
        .on_drag(move |_| on_drag(FrameInput::Window(WindowRequest::Drag)))
        .on_double_press(on_double(FrameInput::Window(WindowRequest::ToggleMaximize)))
        .on_context_menu(move |press| {
            on_menu(FrameInput::Window(WindowRequest::Menu {
                x: press.window_x,
                y: press.window_y,
            }))
        })
}

fn button<Msg: 'static>(id: &str, name: &str, mark: Glyph, msg: Msg) -> Element<Msg> {
    Element::new(NodeKey::formatted(format_args!("{KEY}-{id}")), Role::Button)
        .named(name.to_owned())
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(BUTTON),
                height: Dimension::Px(BUTTON),
            },
            shrink: 0.0,
            justify: Justify::Center,
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .child(glyph(&format!("{KEY}-{id}-mark"), mark, BUTTON_GLYPH))
        .keeps_focus()
        .on_press(msg)
}

fn resize_handle<Msg: 'static>(edge: ResizeEdge, on_input: &OnInput<Msg>) -> Element<Msg> {
    let (inset, size, cursor) = edge_place(edge);
    let on_resize = Arc::clone(on_input);
    Element::container(NodeKey::formatted(format_args!("{KEY}-resize-{}", edge.name())))
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset,
            size,
            ..LayoutStyle::default()
        })
        .cursor(cursor)
        .keeps_focus()
        .on_pointer_down(move |_| on_resize(FrameInput::Window(WindowRequest::Resize(edge))))
}

/// Where the handle of an edge or corner lies, how large it is, and the pointer over it.
fn edge_place(edge: ResizeEdge) -> (Edges<Option<f32>>, Size<Dimension>, Cursor) {
    let at = |top, right, bottom, left| Edges {
        top,
        right,
        bottom,
        left,
    };
    let (zero, corner) = (Some(0.0), Some(CORNER));
    let along_x = Size {
        width: Dimension::Auto,
        height: Dimension::Px(EDGE),
    };
    let along_y = Size {
        width: Dimension::Px(EDGE),
        height: Dimension::Auto,
    };
    let square = Size {
        width: Dimension::Px(CORNER),
        height: Dimension::Px(CORNER),
    };
    match edge {
        ResizeEdge::North => (at(zero, corner, None, corner), along_x, Cursor::NsResize),
        ResizeEdge::South => (at(None, corner, zero, corner), along_x, Cursor::NsResize),
        ResizeEdge::West => (at(corner, None, corner, zero), along_y, Cursor::EwResize),
        ResizeEdge::East => (at(corner, zero, corner, None), along_y, Cursor::EwResize),
        ResizeEdge::NorthWest => (at(zero, None, None, zero), square, Cursor::NwseResize),
        ResizeEdge::SouthEast => (at(None, zero, zero, None), square, Cursor::NwseResize),
        ResizeEdge::NorthEast => (at(zero, zero, None, None), square, Cursor::NeswResize),
        ResizeEdge::SouthWest => (at(None, None, zero, zero), square, Cursor::NeswResize),
    }
}
