//! A code editor over a million lines: the buttons make big documents with one click, so performance is checked
//! without hunting for text to paste.

mod cli;
mod syntax;

pub use cli::{USAGE, run};
use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::{Edges, FlexDirection, LayoutStyle, Overflow, RevealFocus};
pub use zelazo_shell::cli::CliError;
use zelazo_text_core::{Editor, sample};
use zelazo_widgets::{
    CompletionInput, CompletionQuery, CompletionState, DialogButton, DialogLabel, EditorInput, FindInput, FindState,
    TextMenuInput, TextMenuState, apply_input, button, code_editor, column, dialog, dialog_buttons_labeled, find_bar,
    find_shortcut, heading, is_word_char, muted, row_wrap, text_menu, with_completion, with_editor_menu, words_around,
};

pub const EDITOR_KEY: &str = "editor";
/// What the button that shows the colors of a syntax opens.
const SAMPLE_CODE: &str = include_str!("syntax.rs");
/// How many lines above and below the caret the words come from that complete the one being typed.
const WORDS_FROM: usize = 2_000;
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
    Find(FindInput),
    Complete(CompletionInput),
    Menu(TextMenuInput),
    OpenCode,
    /// The window's close button, while there is text to lose.
    AskToDiscard,
    KeepText,
    Discard,
}

#[derive(Default)]
pub struct Notes {
    pub editor: Editor,
    reveal: u64,
    wrap: bool,
    pub find: FindState,
    completion: CompletionState,
    menu: TextMenuState,
    colored: bool,
    /// The question whether to close and lose the text is shown.
    pub asks_to_discard: bool,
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
            Msg::Find(input) => return self.find.apply(&mut self.editor, input).into_task(EDITOR_KEY),
            Msg::Menu(input) => return self.menu.apply(input),
            Msg::Complete(input) => {
                if let Some(completed) = self.completion.apply(input) {
                    completed.into_editor(&mut self.editor);
                }
            }
            Msg::AskToDiscard => self.asks_to_discard = true,
            Msg::KeepText => self.asks_to_discard = false,
            Msg::Discard => return Task::quit(),
            Msg::OpenCode => {
                self.editor.set_text(SAMPLE_CODE);
                self.colored = true;
            }
        }
        Task::none()
    }

    fn close_requested(&self) -> Option<Msg> {
        (self.editor.buffer().len_chars() > 0).then_some(Msg::AskToDiscard)
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let toolbar = row_wrap(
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
                button(cx, "find", "Find").on_press(Msg::Find(FindInput::Open { replacing: false })),
                button(cx, "code", "Open code").on_press(Msg::OpenCode),
            ],
        );
        let mut editor = code_editor(cx, EDITOR_KEY, "Text", &self.editor)
            .reveal_caret(self.reveal)
            .mark_caret_line(true)
            .wrap(self.wrap)
            .comment_mark("//");
        if self.find.open {
            editor = editor.matches(self.editor.find(&self.find.query));
        }
        if self.colored {
            editor = editor.colors(|_, line| syntax::rust_colors(line));
        }
        let editor = with_completion(
            cx,
            EDITOR_KEY,
            &self.completion,
            CompletionQuery::in_editor(cx, EDITOR_KEY, &self.editor, is_word_char),
            |query| query.matching(words_around(&self.editor, query, WORDS_FROM, is_word_char)),
            |list| with_editor_menu(cx, editor.build_with_popup(list, Msg::Editor), &self.editor, Msg::Menu),
            Msg::Complete,
        );
        let page = column(
            cx,
            "page",
            Space::Md,
            [
                Some(heading("title", "Editor")),
                Some(toolbar),
                find_bar(cx, "find-bar", &self.find, &self.editor, Msg::Find),
                Some(editor),
                Some(muted("status", self.status())),
            ]
            .into_iter()
            .flatten(),
        )
        .on_shortcut(|key, modifiers| find_shortcut(key, modifiers).map(Msg::Find));
        let page = page
            .map_node(|mut node| {
                node.layout.padding = Edges::all(cx.space(Space::Lg));
                node.layout.overflow_y = Overflow::Scroll;
                node
            })
            .reveals_focus(RevealFocus::Nearest);
        let menu = text_menu(cx, "text-menu", &self.menu, Msg::Menu);
        Element::container("window")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .fill()
            .child(page.grow())
            .with_children(menu)
            .with_children(self.asks_to_discard.then(|| discard_question(cx)))
    }
}

fn discard_question(cx: &ViewCx) -> Element<Msg> {
    let answers = [
        (DialogButton::Discard, Msg::Discard),
        (DialogButton::Cancel, Msg::KeepText),
    ];
    cx.focus_on_show("discard-buttons-cancel");
    dialog(
        cx,
        "discard",
        "Close the editor?",
        [
            muted("discard-text", "The text is not saved anywhere and will be lost."),
            dialog_buttons_labeled(cx, "discard-buttons", None, answers, |which| {
                let letter = match which {
                    DialogButton::Discard => Some('d'),
                    DialogButton::Cancel => Some('c'),
                    _ => None,
                };
                DialogLabel::new(which.label()).access_key(letter)
            }),
        ],
    )
    .on_key(|key, _| (key == Key::Escape).then_some(Msg::KeepText))
}
