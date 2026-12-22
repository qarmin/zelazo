use zelazo_app::{Element, Space, ViewCx};
use zelazo_text_core::Editor;
use zelazo_widgets::{EditorInput, apply_input, code_editor, column, muted};

const SAMPLE: &str = "fn main() {\n    let mut name = String::from(\"Arthur\");\n    let mut age = 42;\n    println!(\"Hello '{name}', age {age}\");\n    age += 1;\n    name.push('!');\n}\n";
const HEIGHT: f32 = 240.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Editor(EditorInput),
}

pub struct State {
    editor: Editor,
}

impl Default for State {
    fn default() -> Self {
        Self {
            editor: Editor::new(SAMPLE),
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) -> zelazo_app::Task<Msg> {
        let Msg::Editor(input) = msg;
        apply_input(&mut self.editor, input).into_task().map(Msg::Editor)
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "code-example",
            Space::Sm,
            [
                muted(
                    "ce-note",
                    "An editor of code: line numbers, undo, selection, the clipboard.",
                ),
                code_editor(cx, "ce-editor", "Code", &self.editor)
                    .height(HEIGHT)
                    .build(Msg::Editor),
            ],
        )
    }
}
