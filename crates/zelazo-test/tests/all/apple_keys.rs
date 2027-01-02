//! Text fields and an editor edited with the keys of a Mac: `ctrl` is Command there and `meta` is Control.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{EditorInput, ElementExt, apply_input, code_editor, column, text_area, text_input};

const COMMAND: Modifiers = Modifiers::CTRL;
const OPTION: Modifiers = Modifiers::ALT;
const CONTROL: Modifiers = Modifiers::META;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    Note(String),
    Code(EditorInput),
    Shortcut(Key, Modifiers),
    Released(Key),
}

struct Page {
    name: String,
    note: String,
    code: Editor,
    shortcuts: Vec<(Key, Modifiers)>,
    released: Vec<Key>,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(text) => self.name = text,
            Msg::Note(text) => self.note = text,
            Msg::Code(input) => return apply_input(&mut self.code, input).into_task(),
            Msg::Shortcut(key, modifiers) => self.shortcuts.push((key, modifiers)),
            Msg::Released(key) => self.released.push(key),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Name", &self.name)
                    .build()
                    .on_input(Msg::Name)
                    .on_key_up(|key, _| Some(Msg::Released(key))),
                text_area(cx, "note", "Note", &self.note).build().on_input(Msg::Note),
                code_editor(cx, "code", "Code", &self.code)
                    .build(Msg::Code)
                    .height(120.0),
            ],
        )
        .on_shortcut(|key, modifiers| {
            (matches!(key, Key::Tab | Key::Char('s')) && modifiers == COMMAND).then_some(Msg::Shortcut(key, modifiers))
        })
    }
}

fn page(focus: &str) -> Harness<Page> {
    let mut h = Harness::new(Page {
        name: "one two three".to_owned(),
        note: "first line\nsecond line".to_owned(),
        code: Editor::new("alpha beta\ngamma delta"),
        shortcuts: Vec::new(),
        released: Vec::new(),
    })
    .size(400, 400);
    h.set_apple_keys(true);
    h.focus(focus).expect("a field");
    h
}

fn press(h: &mut Harness<Page>, keys: &[(Key, Modifiers)]) {
    for &(key, modifiers) in keys {
        h.press_key(key, modifiers).expect("a key");
    }
}

fn typed(letter: char) -> (Key, Modifiers) {
    (Key::Char(letter), Modifiers::NONE)
}

#[test]
fn command_copies_pastes_and_takes_back() {
    let mut h = page("name");
    press(&mut h, &[(Key::Char('a'), COMMAND), (Key::Char('x'), COMMAND)]);
    assert_eq!(h.app().name, "");
    assert_eq!(h.clipboard().as_deref(), Some("one two three"));
    press(&mut h, &[(Key::Char('v'), COMMAND), (Key::Char('v'), COMMAND)]);
    assert_eq!(h.app().name, "one two threeone two three");
    press(&mut h, &[(Key::Char('z'), COMMAND)]);
    assert_eq!(h.app().name, "one two three");
}

#[test]
fn command_goes_to_the_ends_of_a_line_and_option_by_words() {
    let mut h = page("name");
    press(&mut h, &[(Key::Right, COMMAND), (Key::Left, OPTION), typed('x')]);
    assert_eq!(h.app().name, "one two xthree");
    press(
        &mut h,
        &[(Key::Left, COMMAND), (Key::Right, OPTION), (Key::Backspace, OPTION)],
    );
    assert_eq!(h.app().name.trim_start(), "two xthree");
    press(&mut h, &[(Key::Right, COMMAND), (Key::Backspace, COMMAND)]);
    assert_eq!(h.app().name, "");
}

#[test]
fn a_text_area_goes_to_its_top_and_deletes_only_within_the_line() {
    let mut h = page("note");
    press(&mut h, &[(Key::Up, COMMAND), typed('>'), (Key::Delete, COMMAND)]);
    assert_eq!(h.app().note, ">\nsecond line");
    press(
        &mut h,
        &[(Key::Down, COMMAND), (Key::Left, OPTION), (Key::Backspace, COMMAND)],
    );
    assert_eq!(h.app().note, ">\nline");
}

#[test]
fn control_with_a_letter_moves_and_deletes() {
    let mut h = page("name");
    press(
        &mut h,
        &[
            (Key::Char('a'), CONTROL),
            (Key::Char('d'), CONTROL),
            (Key::Char('f'), CONTROL),
        ],
    );
    press(&mut h, &[(Key::Char('k'), CONTROL)]);
    assert_eq!(h.app().name, "n");
    press(&mut h, &[(Key::Char('e'), CONTROL), (Key::Char('h'), CONTROL)]);
    assert_eq!(h.app().name, "");
}

#[test]
fn the_code_editor_reads_the_same_keys() {
    let mut h = page("code");
    press(
        &mut h,
        &[(Key::Down, COMMAND), (Key::Left, OPTION), (Key::Backspace, COMMAND)],
    );
    assert_eq!(h.app().code.text(), "alpha beta\ndelta");
    press(
        &mut h,
        &[(Key::Up, COMMAND), (Key::Right, OPTION), (Key::Delete, COMMAND)],
    );
    assert_eq!(h.app().code.text().lines().last(), Some("delta"));
    assert!(h.app().code.text().starts_with("alpha"), "{}", h.app().code.text());
    assert!(!h.app().code.text().contains("beta"));
    press(&mut h, &[(Key::Char('z'), COMMAND)]);
    assert_eq!(h.app().code.text(), "alpha beta\ndelta");
}

#[test]
fn control_and_tab_is_the_shortcut_of_the_tabs_and_command_stays_the_applications() {
    let mut h = page("name");
    press(&mut h, &[(Key::Tab, CONTROL), (Key::Char('s'), COMMAND)]);
    assert_eq!(h.app().shortcuts, [(Key::Tab, COMMAND), (Key::Char('s'), COMMAND)]);
}

#[test]
fn a_release_finds_the_press_that_was_read_as_another_key() {
    let mut h = page("name");
    press(&mut h, &[(Key::Left, COMMAND)]);
    h.release_key(Key::Left, Modifiers::NONE).expect("a release");
    assert_eq!(h.app().released, [Key::Home]);
}

#[test]
fn elsewhere_option_and_command_stay_as_pressed() {
    let mut h = page("name");
    h.set_apple_keys(false);
    press(&mut h, &[(Key::Left, COMMAND), typed('x')]);
    assert_eq!(h.app().name, "one two xthree");
    press(&mut h, &[(Key::Backspace, Modifiers::CTRL_SHIFT)]);
    assert_eq!(
        h.app().name,
        "three",
        "Ctrl+Shift+Backspace deletes to the start on every system"
    );
}
