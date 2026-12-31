//! Texts of hundreds of millions of lines or characters, as one paste after another makes them.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{CODE_CHAR_WIDTH, EditorInput, apply_input, code_editor};

struct Huge {
    editor: Editor,
    reveal: u64,
    wrap: bool,
}

impl App for Huge {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input);
        self.reveal += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        code_editor(cx, "ed", "Huge", &self.editor)
            .height(300.0)
            .reveal_caret(self.reveal)
            .wrap(self.wrap)
            .build(|input| input)
    }
}

fn harness(text: &str, wrap: bool) -> Harness<Huge> {
    let app = Huge {
        editor: Editor::new(text),
        reveal: 0,
        wrap,
    };
    Harness::new(app).size(600, 300)
}

#[test]
fn the_end_of_hundreds_of_millions_of_lines_is_reached_by_key_wheel_and_scroll_bar() {
    const LINES: usize = 300_000_000;
    let mut text = "\n".repeat(LINES);
    text.push_str("the end");
    let mut harness = harness(&text, false);
    let end = format!("ed-row-{LINES}");
    let at_the_end = |harness: &mut Harness<Huge>, how: &str| {
        let field = harness.rect("ed").unwrap();
        let line = harness
            .rect(end.as_str())
            .unwrap_or_else(|_| panic!("not built after {how}"));
        let above = harness.rect(format!("ed-row-{}", LINES - 1).as_str()).unwrap();
        assert!(
            (above.y + above.height - line.y).abs() < 0.01,
            "{how}: {above:?} {line:?}"
        );
        let gap = field.y + field.height - (line.y + line.height);
        assert!((0.0..=1.0).contains(&gap), "{how}: {line:?} in {field:?}");
    };
    harness.focus("ed").unwrap();
    harness.press_key(Key::End, Modifiers::CTRL).unwrap();
    at_the_end(&mut harness, "Ctrl+End");
    harness.scroll("ed", 0.0, -5000.0).unwrap();
    harness.rect(end.as_str()).unwrap_err();
    harness.scroll("ed", 0.0, 1e9).unwrap();
    at_the_end(&mut harness, "the wheel");
    harness.scroll("ed", 0.0, -1e11).unwrap();
    harness.rect("ed-row-0").unwrap();
    harness.press_at((593.0, 5.0), Modifiers::NONE, 1).unwrap();
    harness.drag_to(593.0, 299.0).unwrap();
    at_the_end(&mut harness, "the scroll bar");
}

const COLUMNS: usize = 20_000_000;

/// One line of `COLUMNS` letters behind a tab.
fn one_line() -> String {
    let mut text = String::with_capacity(COLUMNS + 1);
    text.push('\t');
    text.extend((0..COLUMNS).map(|at| char::from(b'a' + (at % 26) as u8)));
    text
}

fn caret_index(harness: &Harness<Huge>) -> usize {
    harness.app().editor.selections().primary().head
}

/// The caret stands at `column` of the shown text of `line`, and a press there and three columns on finds it again.
fn caret_and_presses_agree(harness: &mut Harness<Huge>, line: &str, column: usize, how: &str) {
    let at = caret_index(harness);
    let (caret, text) = (
        harness.rect("ed-caret").expect("a caret"),
        harness.rect(line).expect("the line"),
    );
    let expected = text.x + column as f32 * CODE_CHAR_WIDTH;
    assert!(
        (caret.x - expected).abs() <= 1.0,
        "{how}: caret {} text {expected}",
        caret.x
    );
    for off in [-3i32, 0, 3] {
        let x = caret.x + off as f32 * CODE_CHAR_WIDTH + 1.0;
        harness.click((x, caret.y + 9.0)).expect("a press");
        assert_eq!(
            caret_index(harness),
            at.saturating_add_signed(off as isize),
            "{how}: {off}"
        );
        harness.click((caret.x + 1.0, caret.y + 9.0)).expect("a press");
    }
}

fn shown_text(harness: &mut Harness<Huge>, line: &str) -> String {
    let tree = harness.tree().expect("a tree");
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    assert!(
        tree.nodes.len() < 200,
        "{} nodes for a screen of text",
        tree.nodes.len()
    );
    let node = tree.nodes.iter().find(|node| node.key.as_str() == line);
    node.and_then(|node| node.text.clone())
        .unwrap_or_else(|| panic!("{line} is not built"))
}

#[test]
fn the_caret_and_presses_stand_on_the_letters_at_the_end_of_a_line_of_twenty_million_columns() {
    let mut harness = harness(&one_line(), false);
    harness.focus("ed").unwrap();
    harness.press_key(Key::End, Modifiers::NONE).unwrap();
    for _ in 0..10 {
        harness.press_key(Key::Left, Modifiers::NONE).unwrap();
    }
    assert_eq!(caret_index(&harness), COLUMNS + 1 - 10);
    let shown = shown_text(&mut harness, "ed-line-0");
    assert!(shown.len() < 2000, "{}", shown.len());
    caret_and_presses_agree(&mut harness, "ed-line-0", shown.len() - 10, "the end");
    harness.type_text("ed", "Z").unwrap();
    let typed = shown_text(&mut harness, "ed-line-0");
    let in_text = typed.find('Z').unwrap() + 1;
    caret_and_presses_agree(&mut harness, "ed-line-0", in_text, "typed");
    harness.press_key(Key::Home, Modifiers::SHIFT).unwrap();
    shown_text(&mut harness, "ed-line-0");
    let selected = harness.rect("ed-sel-0-0").unwrap();
    let field = harness.rect("ed").unwrap();
    assert!(
        selected.x < field.x + 100.0 && selected.x + selected.width > field.x + field.width,
        "{selected:?}"
    );
}

#[test]
fn a_wrapped_line_of_twenty_million_columns_builds_only_the_rows_in_view() {
    let mut harness = harness(&one_line(), true);
    harness.focus("ed").unwrap();
    harness.press_key(Key::End, Modifiers::NONE).unwrap();
    let tree = harness.tree().unwrap();
    let last = tree
        .nodes
        .iter()
        .rfind(|node| node.key.as_str().starts_with("ed-line-0-"));
    let line = last.map(|node| node.key.as_str().to_owned()).unwrap();
    for _ in 0..10 {
        harness.press_key(Key::Left, Modifiers::NONE).unwrap();
    }
    let shown = shown_text(&mut harness, &line);
    caret_and_presses_agree(&mut harness, &line, shown.len() - 10, "the end");
    harness.press_key(Key::Up, Modifiers::NONE).unwrap();
    let above = harness.rect("ed-caret").unwrap();
    harness.press_key(Key::Down, Modifiers::NONE).unwrap();
    let below = harness.rect("ed-caret").unwrap();
    assert!((below.y - above.y - 18.0).abs() < 0.01, "{above:?} {below:?}");
    harness.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    shown_text(&mut harness, &line);
}
