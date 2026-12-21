use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{button, checkbox, column, label, muted, row, with_tooltip};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Pressed,
    Toggled(bool),
}

#[derive(Default)]
pub struct State {
    presses: u32,
    checked: bool,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Pressed => self.presses += 1,
            Msg::Toggled(checked) => self.checked = checked,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "tooltips",
            Space::Md,
            [
                muted("tt-note", "Hover a widget for a moment to see its tooltip."),
                row(
                    cx,
                    "tt-row",
                    Space::Md,
                    [
                        with_tooltip(
                            cx,
                            "tt-button",
                            button(cx, "tt-press", "Press").on_press(Msg::Pressed),
                            "Counts the presses",
                        ),
                        label("tt-count", format!("pressed {} times", self.presses)),
                    ],
                ),
                with_tooltip(
                    cx,
                    "tt-check",
                    checkbox(cx, "tt-checkbox", "A checkbox with a tooltip", self.checked).on_toggle(Msg::Toggled),
                    "Tooltips are the description of the widget: a screen reader reads them too.",
                ),
            ],
        )
    }
}
