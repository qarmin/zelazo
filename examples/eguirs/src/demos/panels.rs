use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_widgets::{Split, column, heading, label, muted, row_wrap, split_view};

const DEFAULT_LEFT: f32 = 160.0;
const DEFAULT_TOP: f32 = 90.0;
const AREA_HEIGHT: f32 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Left(f32),
    Top(f32),
}

pub struct State {
    left: f32,
    top: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            left: DEFAULT_LEFT,
            top: DEFAULT_TOP,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Left(size) => self.left = size,
            Msg::Top(size) => self.top = size,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let side = column(
            cx,
            "pn-side",
            Space::Sm,
            [
                heading("pn-side-title", "Left Panel"),
                muted("pn-side-note", "Resize me"),
            ],
        );
        let top = column(cx, "pn-top", Space::Sm, [heading("pn-top-title", "Top Panel")]);
        let center = column(
            cx,
            "pn-center",
            Space::Sm,
            [
                heading("pn-center-title", "Central Panel"),
                label("pn-center-text", "The central panel takes what the others leave."),
            ],
        );
        let inner = split_view(cx, "pn-inner", Split::Vertical, self.top, top, center)
            .limits(40.0, 240.0)
            .on_resize(Msg::Top);
        let outer = split_view(cx, "pn-outer", Split::Horizontal, self.left, side, inner)
            .limits(80.0, 320.0)
            .on_resize(Msg::Left);
        row_wrap(cx, "panels", Space::Sm, [outer]).layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(AREA_HEIGHT),
            },
            ..LayoutStyle::default()
        })
    }
}
