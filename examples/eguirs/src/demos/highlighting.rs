use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Edges, LayoutStyle, Style,
    tokens::{color, radius},
};
use zelazo_widgets::{button, column, label};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Label(bool),
    Button(bool),
}

#[derive(Default)]
pub struct State {
    label_hovered: bool,
    button_hovered: bool,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Label(hovered) => self.label_hovered = hovered,
            Msg::Button(hovered) => self.button_hovered = hovered,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let marked = |on: bool| Style {
            fill: Some(if on { color::ACCENT } else { color::SURFACE_VARIANT }.into()),
            foreground: Some(if on { color::ON_ACCENT } else { color::ON_SURFACE }.into()),
            radius: Some(radius::SM.into()),
            ..Style::default()
        };
        let target = Element::container("hl-label")
            .layout(LayoutStyle {
                padding: Edges::all(cx.space(Space::Sm)),
                ..LayoutStyle::default()
            })
            .style(marked(self.button_hovered))
            .on_hover(Msg::Label)
            .child(label("hl-label-text", "Hover me to highlight the button!"));
        let hovered_button = Element::container("hl-button-frame")
            .layout(LayoutStyle {
                padding: Edges::all(cx.space(Space::Xs)),
                ..LayoutStyle::default()
            })
            .style(marked(self.label_hovered))
            .on_hover(Msg::Button)
            .child(button(cx, "hl-button", "Hover the button to highlight the label!").on_press(Msg::Button(true)));
        column(
            cx,
            "highlighting",
            Space::Sm,
            [
                label("hl-note", "This demo demonstrates highlighting a widget."),
                target,
                hovered_button,
            ],
        )
    }
}
