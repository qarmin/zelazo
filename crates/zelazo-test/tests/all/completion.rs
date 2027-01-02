//! Suggestions under the caret of a line field, a text area and a code editor.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{
    CompletionInput, CompletionQuery, CompletionState, EditorInput, ElementExt, Suggestion, apply_input, code_editor,
    column, is_word_char, text_area, text_input, with_completion,
};

const WORDS: [&str; 5] = ["print", "println", "private", "point", "żółty"];

#[derive(Clone, Debug)]
enum Msg {
    Line(String),
    Note(String),
    Edit(EditorInput),
    CompleteLine(CompletionInput),
    CompleteNote(CompletionInput),
    CompleteCode(CompletionInput),
}

#[derive(Default)]
struct Page {
    line: String,
    note: String,
    code: Editor,
    completion: CompletionState,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let (input, field) = match msg {
            Msg::Line(text) => {
                self.line = text;
                return Task::none();
            }
            Msg::Note(text) => {
                self.note = text;
                return Task::none();
            }
            Msg::Edit(input) => return apply_input(&mut self.code, input).into_task(),
            Msg::CompleteCode(input) => {
                if let Some(completed) = self.completion.apply(input) {
                    completed.into_editor(&mut self.code);
                }
                return Task::none();
            }
            Msg::CompleteLine(input) => (input, "line"),
            Msg::CompleteNote(input) => (input, "note"),
        };
        match self.completion.apply(input) {
            Some(completed) => completed.into_field(field),
            None => Task::none(),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let suggest = |query: &CompletionQuery| query.matching(WORDS.map(|word| Suggestion::new(word).note("a word")));
        let line = with_completion(
            cx,
            "line",
            &self.completion,
            CompletionQuery::in_text(cx, "line", &self.line, is_word_char),
            suggest,
            |list| {
                text_input(cx, "line", "Line", &self.line)
                    .build_with_popup(list)
                    .on_input(Msg::Line)
            },
            Msg::CompleteLine,
        );
        let note = with_completion(
            cx,
            "note",
            &self.completion,
            CompletionQuery::in_text(cx, "note", &self.note, is_word_char),
            suggest,
            |list| {
                text_area(cx, "note", "Note", &self.note)
                    .build_with_popup(list)
                    .on_input(Msg::Note)
            },
            Msg::CompleteNote,
        );
        let code = with_completion(
            cx,
            "code",
            &self.completion,
            CompletionQuery::in_editor(cx, "code", &self.code, is_word_char),
            suggest,
            |list| {
                code_editor(cx, "code", "Code", &self.code)
                    .height(120.0)
                    .build_with_popup(list, Msg::Edit)
            },
            Msg::CompleteCode,
        );
        column(cx, "page", Space::Md, [line, note, code])
    }
}

fn harness() -> Harness<Page> {
    Harness::new(Page::default()).size(480, 520)
}

fn listed(h: &mut Harness<Page>, field: &str) -> Vec<String> {
    let start = format!("{field}-suggestion-");
    let tree = h.tree().unwrap_or_else(|error| panic!("{error:?}"));
    tree.nodes
        .iter()
        .filter(|node| node.key.as_str().starts_with(&start) && node.key.as_str().ends_with("-text"))
        .filter_map(|node| node.text.clone())
        .collect()
}

#[test]
fn a_line_is_completed_as_if_typed_and_undone_so() {
    let mut h = harness();
    h.type_text("line", "a pri").unwrap();
    assert_eq!(listed(&mut h, "line"), ["print", "println", "private"]);
    let (list, caret) = (h.rect("line-suggestions").unwrap(), h.rect("line-caret").unwrap());
    assert!(
        list.y >= caret.bottom() && (list.x - caret.x).abs() < 1.0,
        "{list:?} under {caret:?}"
    );
    h.assert_clean();
    h.key(Key::Down).unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().line, "a println");
    assert!(listed(&mut h, "line").is_empty(), "nothing more to complete");
    h.type_text("line", "!").unwrap();
    assert_eq!(h.app().line, "a println!", "the caret stands after the word");
    let undo = |h: &mut Harness<Page>| h.press_key(Key::Char('z'), Modifiers::CTRL).map(drop);
    undo(&mut h).unwrap();
    undo(&mut h).unwrap();
    assert_eq!(h.app().line, "a pri");
}

#[test]
fn an_area_keeps_its_keys_until_there_is_a_list_and_after_escape() {
    let mut h = harness();
    h.type_text("note", "żó").unwrap();
    assert_eq!(listed(&mut h, "note"), ["żółty"]);
    h.key(Key::Tab).unwrap();
    assert_eq!(h.app().note, "żółty");
    h.key(Key::Enter).unwrap();
    h.type_text("note", "pri").unwrap();
    h.key(Key::Escape).unwrap();
    assert!(listed(&mut h, "note").is_empty());
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().note, "żółty\npri\n");
    h.press_key(Key::Space, Modifiers::CTRL).unwrap();
    assert_eq!(listed(&mut h, "note").len(), WORDS.len(), "asked for without a letter");
    h.type_text("note", "zz").unwrap();
    assert!(listed(&mut h, "note").is_empty());
    h.assert_clean();
}

#[test]
fn a_code_editor_is_completed_by_a_press_and_keeps_the_focus() {
    let mut h = harness();
    h.click("code").unwrap();
    h.type_text("code", "x = poi").unwrap();
    h.type_text("code", "(1)").unwrap();
    for _ in 0..3 {
        h.key(Key::Left).unwrap();
    }
    assert!(listed(&mut h, "code").is_empty(), "the caret only passes by");
    h.press_key(Key::Space, Modifiers::CTRL).unwrap();
    assert_eq!(listed(&mut h, "code"), ["point"]);
    h.assert_clean();
    h.click("code-suggestion-0").unwrap();
    assert_eq!(h.app().code.text(), "x = point(1)");
    h.type_text("code", "s").unwrap();
    assert_eq!(h.app().code.text(), "x = points(1)");
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    assert!(listed(&mut h, "code").is_empty(), "text is selected");
}

#[test]
fn the_list_goes_with_the_focus() {
    let mut h = harness();
    h.type_text("line", "pri").unwrap();
    assert_eq!(listed(&mut h, "line").len(), 3);
    h.click("note").unwrap();
    assert!(listed(&mut h, "line").is_empty());
}

#[test]
fn a_list_put_away_in_one_field_comes_in_another_with_the_same_word() {
    let mut h = harness();
    h.type_text("line", "pri").unwrap();
    h.key(Key::Escape).unwrap();
    assert!(listed(&mut h, "line").is_empty());
    h.type_text("note", "pri").unwrap();
    assert_eq!(listed(&mut h, "note"), ["print", "println", "private"]);
    h.key(Key::Down).unwrap();
    h.type_text("code", "pri").unwrap();
    let first = h.runtime().node().find(&"code-suggestion-0".into());
    assert!(
        first.is_some_and(|row| row.state.selected),
        "the mark stays in its field"
    );
}

#[test]
fn the_arrows_walk_past_words_and_the_next_letter_brings_the_list() {
    let mut h = harness();
    h.send(Msg::Edit(EditorInput::Text("pri\npri\npri".to_owned())));
    h.click("code").unwrap();
    let caret = |h: &Harness<Page>| {
        let editor = &h.app().code;
        editor.buffer().position(editor.selections().primary().head)
    };
    h.press_key(Key::Home, Modifiers::CTRL).unwrap();
    h.key(Key::End).unwrap();
    for line in 1..3 {
        h.key(Key::Down).unwrap();
        assert_eq!((caret(&h).line, caret(&h).column), (line, 3));
        assert!(listed(&mut h, "code").is_empty());
    }
    h.type_text("code", "n").unwrap();
    assert_eq!(listed(&mut h, "code"), ["print", "println"]);
    h.key(Key::Backspace).unwrap();
    assert_eq!(listed(&mut h, "code").len(), 3);

    h.type_text("line", "a pri").unwrap();
    h.key(Key::Home).unwrap();
    h.key(Key::End).unwrap();
    assert!(listed(&mut h, "line").is_empty(), "the word was left and come back to");
    h.type_text("line", "n").unwrap();
    assert_eq!(listed(&mut h, "line"), ["print", "println"]);
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert!(listed(&mut h, "line").is_empty(), "taken back, not typed");
}

#[test]
fn escape_lets_go_of_selected_lines_without_a_list_so_tab_leaves_the_editor() {
    let mut h = harness();
    h.send(Msg::Edit(EditorInput::Text("one\npri".to_owned())));
    h.click("code").unwrap();
    h.press_key(Key::Home, Modifiers::CTRL).unwrap();
    h.press_key(
        Key::End,
        Modifiers {
            shift: true,
            ..Modifiers::CTRL
        },
    )
    .unwrap();
    assert!(h.app().code.selects_lines());
    h.key(Key::Escape).unwrap();
    assert!(listed(&mut h, "code").is_empty());
    h.key(Key::Tab).unwrap();
    assert_eq!(h.app().code.text(), "one\npri");
    assert_ne!(
        h.runtime()
            .ui()
            .focus
            .as_ref()
            .map(|key| key.as_str().to_owned())
            .as_deref(),
        Some("code")
    );
}

struct Long {
    text: String,
    completion: CompletionState,
}

impl App for Long {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Line(text) => self.text = text,
            Msg::CompleteLine(input) => drop(self.completion.apply(input)),
            _ => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        with_completion(
            cx,
            "line",
            &self.completion,
            CompletionQuery::in_text(cx, "line", &self.text, is_word_char),
            |query| query.matching((10..40).map(|number| Suggestion::new(format!("row_{number}")))),
            |list| {
                text_input(cx, "line", "Line", &self.text)
                    .build_with_popup(list)
                    .on_input(Msg::Line)
            },
            Msg::CompleteLine,
        )
    }
}

#[test]
fn a_list_scrolled_by_the_wheel_starts_from_its_top_for_another_word() {
    let mut h = Harness::new(Long {
        text: String::new(),
        completion: CompletionState::default(),
    })
    .size(480, 420);
    h.type_text("line", "r").unwrap();
    let list = h.rect("line-suggestions").unwrap();
    let marked_is_shown = |h: &mut Harness<Long>| h.rect("line-suggestion-0").unwrap().y >= list.y;
    assert!(marked_is_shown(&mut h));
    h.scroll_at(list.x + 20.0, list.y + 40.0, 0.0, 200.0).unwrap();
    assert!(!marked_is_shown(&mut h), "the wheel looks further down");
    h.type_text("line", "o").unwrap();
    assert!(marked_is_shown(&mut h), "the one Enter takes is in view again");
}

#[test]
fn a_long_suggestion_in_a_narrow_window_is_cut_with_an_ellipsis_and_not_by_the_window() {
    struct Narrow(CompletionState);
    impl App for Narrow {
        type Msg = CompletionInput;

        fn update(&mut self, input: CompletionInput) -> Task<CompletionInput> {
            drop(self.0.apply(input));
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<CompletionInput> {
            let query = CompletionQuery::in_text(cx, "line", "ro", is_word_char);
            let long = Suggestion::new("row_with_a_name_that_is_longer_than_the_window").note("a word");
            with_completion(
                cx,
                "line",
                &self.0,
                query,
                |query| query.matching([long]),
                |list| text_input(cx, "line", "Line", "ro").build_with_popup(list),
                |input| input,
            )
        }
    }
    let mut h = Harness::new(Narrow(CompletionState::default())).size(200, 300);
    h.focus("line").unwrap();
    h.press_key(Key::Space, Modifiers::CTRL).unwrap();
    let list = h.rect("line-suggestions").unwrap();
    assert!(list.x >= 0.0 && list.right() <= 200.0, "{list:?}");
    h.resize(900, 300);
    assert_eq!(
        h.rect("line-suggestions").unwrap().width,
        420.0,
        "the most in a wide one"
    );
    h.assert_clean();
}
