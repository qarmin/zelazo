//! A board of tiles in a zoom view, on the Layout page: zoomed by a double press, two fingers, Ctrl and the wheel, or
//! the buttons, and moved by a drag once zoomed in.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::tokens::color;
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size, Style};
use zelazo_widgets::{ButtonKind, button, column, muted, row, zoom_view};

use crate::{Gallery, Msg};

const SIDE: usize = 4;
const TILES: [(&str, &str); 3] = [
    (color::ACCENT, color::ON_ACCENT),
    (color::SUCCESS, color::ON_SUCCESS),
    (color::WARNING, color::ON_WARNING),
];

fn grown(direction: FlexDirection) -> LayoutStyle {
    LayoutStyle {
        direction,
        grow: 1.0,
        gap: 4.0,
        ..LayoutStyle::default()
    }
}

fn board() -> Element<Msg> {
    let rows = (0..SIDE).map(|y| {
        let tiles = (0..SIDE).map(move |x| {
            let index = y * SIDE + x;
            let (fill, ink) = TILES.iter().cycle().nth(x + y).copied().unwrap_or_default();
            let name = format!("{}{}", char::from(b'A' + x as u8), y + 1);
            Element::text(format!("tile-{index}"), name)
                .layout(LayoutStyle {
                    padding: zelazo_ir::Edges::all(4.0),
                    ..grown(FlexDirection::Column)
                })
                .style(Style {
                    fill: Some(fill.into()),
                    foreground: Some(ink.into()),
                    radius: Some("4".into()),
                    ..Style::default()
                })
        });
        Element::container(format!("board-row-{y}"))
            .layout(grown(FlexDirection::Row))
            .with_children(tiles)
    });
    Element::container("board")
        .layout(grown(FlexDirection::Column))
        .with_children(rows)
}

impl Gallery {
    pub(crate) fn zoomed(&self, cx: &ViewCx) -> Element<Msg> {
        let view = zoom_view(cx, "zoom", &self.zoom).max(4.0);
        let buttons = row(
            cx,
            "zoom-buttons",
            Space::Xs,
            [
                button(cx, "zoom-in", "+")
                    .kind(ButtonKind::Secondary)
                    .on_press(Msg::Zoom(view.by(2.0))),
                button(cx, "zoom-out", "-")
                    .kind(ButtonKind::Secondary)
                    .on_press(Msg::Zoom(view.by(0.5))),
                muted("zoom-value", format!("x{}", self.zoom.zoom())),
            ],
        );
        let board = Element::container("zoom-box")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(220.0),
                    height: Dimension::Px(220.0),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(view.build(board(), Msg::Zoom));
        column(
            cx,
            "zoom-column",
            Space::Sm,
            [
                muted(
                    "zoom-hint",
                    "Double press, pinch or Ctrl and the wheel zoom; a drag moves",
                ),
                buttons,
                board,
            ],
        )
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Sm),
            size: Size {
                width: Dimension::Px(220.0),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
    }
}
