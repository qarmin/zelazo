use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Overflow, Size, Style, tokens::color};
use zelazo_widgets::{ElementExt, column, heading, label, muted, text_area};

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.";
const SCROLL_HEIGHT: f32 = 110.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Text(String),
}

#[derive(Default)]
pub struct State {
    text: String,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Text(text) => self.text = text,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let scrolling = Element::container("wr-scroll")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(SCROLL_HEIGHT),
                },
                shrink: 0.0,
                direction: zelazo_ir::FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .style(Style {
                border: Some(color::BORDER.into()),
                ..Style::default()
            })
            .child(muted("wr-scroll-text", LOREM.repeat(3)).layout(LayoutStyle {
                shrink: 0.0,
                ..LayoutStyle::default()
            }));
        column(
            cx,
            "window-resize",
            Space::Sm,
            [
                label(
                    "wr-note",
                    "Drag the right or bottom edge or the corner of this window: the text reflows.",
                ),
                heading("wr-flow", "A text that wraps"),
                label("wr-wrapped", LOREM),
                heading("wr-region", "A region with its own scroll bar"),
                scrolling,
                text_area(cx, "wr-text", "Type here", self.text.clone())
                    .placeholder("Type here")
                    .build()
                    .on_input(Msg::Text),
            ],
        )
    }
}
