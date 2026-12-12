//! A code editor over a million lines: the buttons make big documents with one click, so performance is checked
//! without hunting for text to paste.

mod cli;

pub use cli::{USAGE, run};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::Edges;
pub use zelazo_shell::cli::CliError;
use zelazo_text_core::{Editor, sample};
use zelazo_widgets::{EditorInput, apply_input, button, code_editor, column, heading, muted, row};

pub const EDITOR_KEY: &str = "editor";
pub const SMALL_BATCH: usize = 1_000;
pub const BIG_BATCH: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Editor(EditorInput),
    AddLines(usize),
    CopyLines(usize),
    Paste,
    Pasted(Option<String>),
    Undo,
    Redo,
    ToggleWrap,
}

#[derive(Default)]
pub struct Notes {
    pub editor: Editor,
    reveal: u64,
    wrap: bool,
}

impl Notes {
    pub fn with_text(text: &str) -> Self {
        Self {
            editor: Editor::new(text),
            ..Self::default()
        }
    }

    pub fn status(&self) -> String {
        let buffer = self.editor.buffer();
        let caret = buffer.position(self.editor.selections().primary().head);
        format!(
            "{} lines, {} chars | Ln {}, Col {}",
            buffer.len_lines(),
            buffer.len_chars(),
            caret.line + 1,
            caret.column + 1
        )
    }
}

impl App for Notes {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.reveal += 1;
        match msg {
            Msg::Editor(input) => return apply_input(&mut self.editor, input).into_task(),
            Msg::AddLines(count) => self.editor.append_sample_lines(count),
            Msg::CopyLines(count) => return Task::copy_to_clipboard(sample::lines(1, count)),
            Msg::Paste => return Task::read_clipboard(Msg::Pasted),
            Msg::Pasted(text) => self.editor.insert(&text.unwrap_or_default()),
            Msg::Undo => {
                self.editor.undo();
            }
            Msg::Redo => {
                self.editor.redo();
            }
            Msg::ToggleWrap => self.wrap = !self.wrap,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let toolbar = row(
            cx,
            "toolbar",
            Space::Sm,
            [
                button(cx, "add-1k", "Add 1 000 lines").on_press(Msg::AddLines(SMALL_BATCH)),
                button(cx, "add-100k", "Add 100 000 lines").on_press(Msg::AddLines(BIG_BATCH)),
                button(cx, "copy-100k", "Copy 100 000 lines").on_press(Msg::CopyLines(BIG_BATCH)),
                button(cx, "paste", "Paste").on_press(Msg::Paste),
                button(cx, "undo", "Undo").on_press(Msg::Undo),
                button(cx, "redo", "Redo").on_press(Msg::Redo),
                button(cx, "wrap", if self.wrap { "No wrap" } else { "Wrap" }).on_press(Msg::ToggleWrap),
            ],
        );
        let editor = code_editor(cx, EDITOR_KEY, "Text", &self.editor)
            .reveal_caret(self.reveal)
            .wrap(self.wrap)
            .build(Msg::Editor);
        let page = column(
            cx,
            "page",
            Space::Md,
            [
                heading("title", "Editor"),
                toolbar,
                editor,
                muted("status", self.status()),
            ],
        );
        page.map_node(|mut node| {
            node.layout.padding = Edges::all(cx.space(Space::Lg));
            node
        })
    }
}
