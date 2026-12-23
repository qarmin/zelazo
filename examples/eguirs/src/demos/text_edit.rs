use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_ir::TextAlign;
use zelazo_widgets::{ElementExt, button, column, label, muted, row_wrap, segmented, text_area};

pub const FIELD_KEY: &str = "te-field";
const ALIGNS: [TextAlign; 3] = [TextAlign::Start, TextAlign::Center, TextAlign::End];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Text(String),
    Clear,
    CursorToStart,
    CursorToEnd,
    Across(usize),
    Down(usize),
}

pub struct State {
    text: String,
    /// Indexes into `ALIGNS`.
    across: usize,
    down: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            text: "Edit this text".to_owned(),
            across: 0,
            down: 0,
        }
    }
}

fn align(index: usize) -> TextAlign {
    ALIGNS.get(index).copied().unwrap_or(TextAlign::Start)
}

impl State {
    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Text(text) => self.text = text,
            Msg::Clear => self.text.clear(),
            Msg::Across(across) => self.across = across,
            Msg::Down(down) => self.down = down,
            Msg::CursorToStart => return Task::select_text(FIELD_KEY, 0, 0),
            Msg::CursorToEnd => {
                let end = self.text.chars().count();
                return Task::select_text(FIELD_KEY, end, end);
            }
        }
        Task::none()
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "text-edit",
            Space::Sm,
            [
                label("te-title", "Advanced usage of TextEdit."),
                text_area(cx, FIELD_KEY, "Type something!", self.text.clone())
                    .placeholder("Type something!")
                    .align(align(self.across))
                    .vertical_align(align(self.down))
                    .build()
                    .on_input(Msg::Text),
                row_wrap(
                    cx,
                    "te-align",
                    Space::Md,
                    [
                        segmented(cx, "te-across", "Across", ["Left", "Center", "Right"], self.across)
                            .on_select(Msg::Across),
                        segmented(cx, "te-down", "Down", ["Top", "Middle", "Bottom"], self.down).on_select(Msg::Down),
                    ],
                ),
                row_wrap(
                    cx,
                    "te-move",
                    Space::Sm,
                    [
                        muted("te-move-label", "Move cursor to the:"),
                        button(cx, "te-start", "start").on_press(Msg::CursorToStart),
                        button(cx, "te-end", "end").on_press(Msg::CursorToEnd),
                        button(cx, "te-clear", "Clear").danger().on_press(Msg::Clear),
                    ],
                ),
            ],
        )
    }
}
