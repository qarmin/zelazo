//! The keys of text fields as desktops have them: lines and pages of a text area, the clipboard by Insert and Delete,
//! what one undo takes back.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{InputMode, NodeKey};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{ElementExt, column, text_area, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Note(String),
    Name(String),
    Secret(String),
}

#[derive(Default)]
struct Form {
    note: String,
    name: String,
    secret: String,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Note(text) => self.note = text,
            Msg::Name(text) => self.name = text,
            Msg::Secret(text) => self.secret = text,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let note = text_area(cx, "note", "Note", &self.note);
        let secret = text_input(cx, "secret", "Secret", &self.secret).masked(true);
        column(
            cx,
            "root",
            Space::Md,
            [
                note.build().on_input(Msg::Note).width(200.0).height(100.0),
                text_input(cx, "name", "Name", &self.name).build().on_input(Msg::Name),
                secret.build().on_input(Msg::Secret),
            ],
        )
    }
}

fn form(note: &str) -> Harness<Form> {
    let mut h = Harness::new(Form {
        note: note.to_owned(),
        ..Form::default()
    })
    .size(300, 300);
    h.focus("note").expect("the area");
    h.press_key(Key::Home, Modifiers::CTRL).expect("a key");
    h
}

fn caret(h: &Harness<Form>, key: &str) -> usize {
    let cursor = h.runtime().ui().text.get(&NodeKey::new(key));
    cursor.expect("a caret").caret
}

fn keys(h: &mut Harness<Form>, keys: &[Key]) {
    for key in keys {
        h.press_key(*key, Modifiers::NONE).expect("a key");
    }
}

#[test]
fn home_and_end_go_to_the_ends_of_the_line_and_with_ctrl_of_the_text() {
    let mut h = form("first\nsecond\n\nlast");
    keys(&mut h, &[Key::Down, Key::Right, Key::End]);
    assert_eq!(caret(&h, "note"), "first\nsecond".len());
    keys(&mut h, &[Key::Home]);
    assert_eq!(caret(&h, "note"), "first\n".len());
    h.press_key(Key::End, Modifiers::SHIFT).unwrap();
    assert_eq!(
        h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Copied
    );
    assert_eq!(h.clipboard().as_deref(), Some("second"));
    keys(&mut h, &[Key::Down, Key::End, Key::Home]);
    assert_eq!(
        caret(&h, "note"),
        "first\nsecond\n".len(),
        "an empty line has one place"
    );
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    assert_eq!(caret(&h, "note"), h.app().note.len());
    h.press_key(Key::Home, Modifiers::CTRL).unwrap();
    assert_eq!(caret(&h, "note"), 0);
}

#[test]
fn home_and_end_stop_where_a_long_line_wraps() {
    let mut h = form("one two three four five six seven eight nine ten");
    keys(&mut h, &[Key::End]);
    let end = caret(&h, "note");
    assert!(end > 5 && end < h.app().note.len(), "{end}");
    let first = h.rect("note-caret").unwrap();
    keys(&mut h, &[Key::Right, Key::Right, Key::Home]);
    let second = h.rect("note-caret").unwrap();
    assert!(second.y > first.y, "{second:?} under {first:?}");
    assert_eq!(caret(&h, "note"), end + 1, "after the space the line broke at");
    keys(&mut h, &[Key::Home]);
    assert_eq!(caret(&h, "note"), end + 1, "and there it stays");
}

#[test]
fn the_caret_keeps_its_column_across_a_shorter_line() {
    let mut h = form("a long line\nab\nanother line");
    keys(&mut h, &[Key::Right; 8]);
    let start = h.rect("note-caret").unwrap();
    keys(&mut h, &[Key::Down]);
    assert_eq!(caret(&h, "note"), "a long line\nab".len());
    keys(&mut h, &[Key::Down]);
    let below = h.rect("note-caret").unwrap();
    assert!((below.x - start.x).abs() < 6.0, "{below:?} under {start:?}");
    keys(&mut h, &[Key::Up, Key::Up]);
    assert_eq!(caret(&h, "note"), 8);
    keys(&mut h, &[Key::Down, Key::Down, Key::Down, Key::Up]);
    assert_eq!(
        caret(&h, "note"),
        "a long line\nab".len(),
        "the end of the text is a column of its own"
    );
    keys(&mut h, &[Key::Left, Key::Down]);
    let after = h.rect("note-caret").unwrap();
    assert!(
        after.x < start.x - 20.0,
        "a move to the side sets another column: {after:?}"
    );
}

#[test]
fn page_keys_move_by_what_the_area_shows() {
    let lines: Vec<String> = (0..40).map(|line| format!("line {line}")).collect();
    let mut h = form(&lines.join("\n"));
    let line_of = |h: &Harness<Form>| {
        h.app()
            .note
            .get(..caret(h, "note"))
            .expect("text")
            .matches('\n')
            .count()
    };
    keys(&mut h, &[Key::PageDown]);
    let page = line_of(&h);
    assert!((2..8).contains(&page), "{page}");
    keys(&mut h, &[Key::PageDown]);
    assert_eq!(line_of(&h), 2 * page);
    keys(&mut h, &[Key::PageUp]);
    assert_eq!(line_of(&h), page);
    keys(&mut h, &[Key::PageDown; 40]);
    assert_eq!(caret(&h, "note"), h.app().note.len());
    h.press_key(Key::PageUp, Modifiers::SHIFT).unwrap();
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    assert_eq!(h.app().note.lines().count(), 40 - page, "Shift selects");
    h.assert_clean();
}

#[test]
fn insert_and_delete_are_the_clipboard_with_ctrl_and_shift() {
    let mut h = form("");
    h.type_text("name", "Ada Lovelace").unwrap();
    h.press_key(Key::Left, Modifiers::CTRL).unwrap();
    h.press_key(Key::End, Modifiers::SHIFT).unwrap();
    assert_eq!(h.press_key(Key::Insert, Modifiers::CTRL).unwrap(), KeyOutcome::Copied);
    assert_eq!(h.clipboard().as_deref(), Some("Lovelace"));
    h.press_key(Key::Home, Modifiers::SHIFT).unwrap();
    assert_eq!(h.press_key(Key::Delete, Modifiers::SHIFT).unwrap(), KeyOutcome::Edited);
    let cut = h.clipboard().unwrap();
    let left = h.app().name.clone();
    assert_eq!(format!("{cut}{left}"), "Ada Lovelace");
    assert_eq!(h.press_key(Key::Insert, Modifiers::SHIFT).unwrap(), KeyOutcome::Edited);
    assert_eq!(h.app().name, "Ada Lovelace");
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    h.press_key(Key::Delete, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().name, "Ada Lovelace", "nothing selected, nothing cut");
}

#[test]
fn a_held_backspace_is_one_undo_and_so_are_letters_of_an_input_method() {
    let mut h = form("");
    let long = "x".repeat(300);
    h.type_text("name", &long).unwrap();
    keys(&mut h, &[Key::Backspace; 300]);
    assert_eq!(h.app().name, "");
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().name, long);

    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    for letter in ["ż", "ó", "ł", "w"] {
        h.ime_commit(letter).unwrap();
    }
    assert_eq!(h.app().name, "żółw");
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().name, long);
}

#[test]
fn a_secret_keeps_no_copies_of_what_was_typed() {
    let mut h = form("");
    let mode = h
        .runtime()
        .node()
        .find(&NodeKey::new("secret"))
        .map(|node| node.input_mode);
    assert_eq!(mode, Some(InputMode::Password));
    h.type_text("secret", "hunter2").unwrap();
    keys(&mut h, &[Key::Backspace]);
    let undone = h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(undone, KeyOutcome::Ignored);
    assert_eq!(h.app().secret, "hunter");
}
