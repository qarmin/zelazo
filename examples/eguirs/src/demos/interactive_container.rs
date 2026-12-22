use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Cursor, Edges, LayoutStyle, Style,
    tokens::{color, radius},
};
use zelazo_widgets::{button, column, label, row_wrap};

const BIG_STEP: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Clicked,
    Reset,
    Add,
}

#[derive(Default)]
pub struct State {
    count: u32,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Clicked => self.count += 1,
            Msg::Reset => self.count = 0,
            Msg::Add => self.count += BIG_STEP,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let container = Element::container("ic-container")
            .layout(LayoutStyle {
                padding: Edges::all(cx.space(Space::Md)),
                ..LayoutStyle::default()
            })
            .style(Style {
                border: Some(color::BORDER.into()),
                radius: Some(radius::SM.into()),
                ..Style::default()
            })
            .cursor(Cursor::Pointer)
            .on_press(Msg::Clicked)
            .child(column(
                cx,
                "ic-inner",
                Space::Sm,
                [
                    label("ic-count", format!("Count: {}", self.count)),
                    row_wrap(
                        cx,
                        "ic-buttons",
                        Space::Sm,
                        [
                            button(cx, "ic-reset", "Reset").on_press(Msg::Reset),
                            button(cx, "ic-add", "+ 100").on_press(Msg::Add),
                        ],
                    ),
                ],
            ));
        column(
            cx,
            "interactive-container",
            Space::Sm,
            [
                label(
                    "ic-note",
                    "The whole container is clickable; the buttons inside keep their own action.",
                ),
                container,
            ],
        )
    }
}
