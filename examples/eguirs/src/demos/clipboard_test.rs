use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_widgets::{ElementExt, button, column, label, muted, row_wrap, text_input};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Text(String),
    Copy,
    Paste,
    Pasted(Option<String>),
}

pub struct State {
    text: String,
    status: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            text: "Example text you can copy-and-paste".to_owned(),
            status: "Nothing pasted yet".to_owned(),
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Text(text) => self.text = text,
            Msg::Copy => return Task::copy_to_clipboard(self.text.clone()),
            Msg::Paste => return Task::read_clipboard(Msg::Pasted),
            Msg::Pasted(Some(text)) => {
                self.status = format!("Pasted {} characters", text.chars().count());
                self.text = text;
            }
            Msg::Pasted(None) => self.status = "The clipboard holds no text".to_owned(),
        }
        Task::none()
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "clipboard-test",
            Space::Sm,
            [
                label("cb-note", "zelazo integrates with the system clipboard."),
                label("cb-note-2", "Try copy-cut-pasting text in the text edit below."),
                row_wrap(
                    cx,
                    "cb-row",
                    Space::Sm,
                    [
                        text_input(cx, "cb-text", "Text to copy", self.text.clone())
                            .build()
                            .on_input(Msg::Text),
                        button(cx, "cb-copy", "Copy").on_press(Msg::Copy),
                        button(cx, "cb-paste", "Paste").on_press(Msg::Paste),
                    ],
                ),
                muted("cb-status", self.status.clone()),
            ],
        )
    }
}
