use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{ElementExt, button, checkbox, column, label, row_wrap, text_input};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Flag(bool),
    Text(String),
    Undo,
    Redo,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Value {
    flag: bool,
    text: String,
}

#[derive(Default)]
pub struct State {
    value: Value,
    undos: Vec<Value>,
    redos: Vec<Value>,
}

impl State {
    fn change(&mut self, value: Value) {
        if value != self.value {
            self.undos.push(std::mem::replace(&mut self.value, value));
            self.redos.clear();
        }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Flag(flag) => self.change(Value {
                flag,
                ..self.value.clone()
            }),
            Msg::Text(text) => self.change(Value {
                text,
                ..self.value.clone()
            }),
            Msg::Undo => {
                if let Some(previous) = self.undos.pop() {
                    self.redos.push(std::mem::replace(&mut self.value, previous));
                }
            }
            Msg::Redo => {
                if let Some(next) = self.redos.pop() {
                    self.undos.push(std::mem::replace(&mut self.value, next));
                }
            }
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let undo = button(cx, "ur-undo", "Undo").disabled(self.undos.is_empty());
        let redo = button(cx, "ur-redo", "Redo").disabled(self.redos.is_empty());
        column(
            cx,
            "undo-redo",
            Space::Sm,
            [
                label(
                    "ur-note",
                    "This demo only has a flag and a text; every change can be undone.",
                ),
                checkbox(cx, "ur-flag", "A flag", self.value.flag).on_toggle(Msg::Flag),
                text_input(cx, "ur-text", "Text", self.value.text.clone())
                    .build()
                    .on_input(Msg::Text),
                row_wrap(
                    cx,
                    "ur-buttons",
                    Space::Sm,
                    [undo.on_press(Msg::Undo), redo.on_press(Msg::Redo)],
                ),
            ],
        )
    }
}
