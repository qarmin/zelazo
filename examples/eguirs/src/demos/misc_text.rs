//! The Misc Demos sections about text, a box to resize and a painted icon.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Edges, Justify, LayoutStyle, Polyline, Size, Style,
    tokens::{color, typography},
};
use zelazo_widgets::{Span, column, label, muted, resizable, rich_text, row, row_wrap, slider};

use super::canvas::{dot, sized, stroke};

const ROTATED: &str = "Rotated text";
const ROTATION_SIDE: f32 = 140.0;
const ICON: f32 = 16.0;
const ICON_STROKE: f32 = 1.0;
const FULL_TURN: f64 = 360.0;
const OPAQUE_PERCENT: u8 = 100;
const SMALLEST: Size<f32> = Size {
    width: 80.0,
    height: 48.0,
};
const LARGEST: Size<f32> = Size {
    width: 1000.0,
    height: 400.0,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Rotation(f64),
    Resized(Size<f32>),
}

pub struct State {
    rotation: f64,
    size: Size<f32>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            rotation: 30.0,
            size: Size {
                width: 260.0,
                height: 100.0,
            },
        }
    }
}

pub fn layout_view<Msg: Clone>(cx: &ViewCx) -> Element<Msg> {
    let spans = [
        Span::plain("This is a demonstration of a paragraph with "),
        Span::strong("strong"),
        Span::plain(", "),
        Span::emphasis("slanted"),
        Span::plain(", "),
        Span::strong("strong and slanted").italic(),
        Span::plain(", "),
        Span::code("monospace"),
        Span::plain(" and "),
        Span::plain("weak").muted(),
        Span::plain(" text, "),
        Span::plain("underlined").underlined(),
        Span::plain(", "),
        Span::plain("struck out").struck_out(),
        Span::plain(", with a "),
        Span::plain("background").fill(color::SURFACE_VARIANT),
        Span::plain(" or "),
        Span::plain("larger").typography(typography::HEADING),
        Span::plain(", which wraps where the window ends."),
    ];
    rich_text(cx, "misc-mixed", &spans)
}

/// A disc with a line across it, drawn from lines and round boxes.
pub fn icon_view<Msg: 'static>(cx: &ViewCx) -> Element<Msg> {
    let middle = ICON / 2.0;
    let line = Polyline::new(vec![[middle, ICON_STROKE], [middle, ICON - ICON_STROKE]], ICON_STROKE);
    let icon = Element::container("misc-icon")
        .layout(sized(ICON, ICON))
        .with_children([
            dot("misc-icon-disc", middle, middle, middle - 1.0, color::ON_SURFACE_MUTED),
            stroke("misc-icon-line", line, ICON, ICON, color::ON_SURFACE, OPAQUE_PERCENT),
        ]);
    let note = label("misc-icon-note", "You can pretty easily paint your own small icons:");
    row_wrap(cx, "misc-icons", Space::Sm, [note, icon])
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Rotation(degrees) => self.rotation = degrees,
            Msg::Resized(size) => self.size = size,
        }
    }

    pub fn rotation_view(&self, cx: &ViewCx) -> Element<Msg> {
        let text = label("misc-rotated", ROTATED).style(Style::default().rotate(self.rotation as f32));
        let stage = Element::container("misc-rotation-stage")
            .layout(LayoutStyle {
                justify: Justify::Center,
                align_items: Align::Center,
                ..sized(ROTATION_SIDE, ROTATION_SIDE)
            })
            .style(outlined())
            .child(text);
        let angle = row(
            cx,
            "misc-rotation-row",
            Space::Sm,
            [
                slider("misc-rotation-angle", "Rotation", self.rotation, 0.0..=FULL_TURN)
                    .step(1.0)
                    .width(200.0)
                    .on_change(Msg::Rotation),
                muted("misc-rotation-value", format!("{:.0}\u{b0}", self.rotation)),
            ],
        );
        column(cx, "misc-rotation", Space::Sm, [angle, stage])
    }

    pub fn resize_view(&self, cx: &ViewCx) -> Element<Msg> {
        let inside = column(
            cx,
            "misc-resize-inside",
            Space::Xs,
            [
                label("misc-resize-text", "This box can be resized!"),
                muted(
                    "misc-resize-hint",
                    "Just pull the handle on the bottom right, or focus it and use the arrow keys",
                ),
            ],
        );
        let framed = Element::container("misc-resize-frame")
            .layout(LayoutStyle {
                padding: Edges::all(cx.space(Space::Sm)),
                grow: 1.0,
                ..LayoutStyle::default()
            })
            .style(outlined())
            .child(inside);
        resizable(cx, "misc-resize", self.size, framed)
            .limits(SMALLEST, LARGEST)
            .on_resize(Msg::Resized)
    }
}

fn outlined() -> Style {
    Style {
        border: Some(color::BORDER.into()),
        ..Style::default()
    }
}
