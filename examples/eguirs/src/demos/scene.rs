use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size, Style, tokens::color};
use zelazo_widgets::{
    ElementExt, ZoomInput, ZoomState, button, checkbox, column, label, muted, row_wrap, slider, text_input, zoom_view,
};

const VIEW_HEIGHT: f32 = 300.0;
const MAX_ZOOM: f32 = 4.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Zoom(ZoomInput),
    Reset,
    Checked(bool),
    Value(f64),
    Text(String),
}

#[derive(Default)]
pub struct State {
    zoom: ZoomState,
    checked: bool,
    value: f64,
    text: String,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Zoom(input) => self.zoom.apply(input),
            Msg::Reset => self.zoom = ZoomState::default(),
            Msg::Checked(checked) => self.checked = checked,
            Msg::Value(value) => self.value = value,
            Msg::Text(text) => self.text = text,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let view = zoom_view(cx, "scene-zoom", &self.zoom).max(MAX_ZOOM);
        let controls = row_wrap(
            cx,
            "scene-controls",
            Space::Xs,
            [
                button(cx, "scene-in", "+").on_press(Msg::Zoom(view.by(2.0))),
                button(cx, "scene-out", "-").on_press(Msg::Zoom(view.by(0.5))),
                button(cx, "scene-reset", "Reset view").on_press(Msg::Reset),
                muted("scene-value", format!("x{:.2}", self.zoom.zoom())),
            ],
        );
        let clipped = Element::container("scene-clip")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(column(
                cx,
                "scene-sample",
                Space::Sm,
                [
                    label("scene-sample-title", "Anything can sit on a scene"),
                    checkbox(cx, "scene-check", "A checkbox", self.checked).on_toggle(Msg::Checked),
                    slider("scene-slider", "A slider", self.value, 0.0..=10.0)
                        .width(200.0)
                        .on_change(Msg::Value),
                    text_input(cx, "scene-text", "Text", self.text.clone())
                        .build()
                        .on_input(Msg::Text),
                    button(cx, "scene-button", "A button").on_press(Msg::Checked(true)),
                ],
            ));
        let scene = Element::container("scene-box")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(VIEW_HEIGHT),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                border: Some(color::BORDER.into()),
                ..Style::default()
            })
            .child(view.build(clipped, Msg::Zoom));
        column(
            cx,
            "scene",
            Space::Sm,
            [
                label(
                    "scene-note",
                    "Pan by dragging, zoom with a pinch, Ctrl and the wheel or a double press.",
                ),
                controls,
                scene,
            ],
        )
    }
}
