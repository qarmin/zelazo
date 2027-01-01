//! Ctrl+Z and Ctrl+Shift+Z (or Ctrl+Y) in a plain text field.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{ElementExt, button, column, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    Clear,
}

#[derive(Default)]
struct Form {
    name: String,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Clear => self.name.clear(),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
                button(cx, "clear", "Clear").on_press(Msg::Clear),
            ],
        )
    }
}

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};
const CTRL_SHIFT: Modifiers = Modifiers {
    ctrl: true,
    shift: true,
    ..Modifiers::NONE
};

fn typed<A: App>(h: &mut Harness<A>, text: &str) {
    for character in text.chars() {
        h.press_key(Key::Char(character), Modifiers::NONE).expect("a key");
    }
}

#[test]
fn ctrl_z_takes_back_a_word_at_a_time_and_ctrl_shift_z_brings_it_back() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    h.focus("name").unwrap();
    typed(&mut h, "Ada Love");
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    assert_eq!(h.app().name, "Ada Lov");
    assert_eq!(h.press_key(Key::Char('z'), CTRL).unwrap(), KeyOutcome::Edited);
    assert_eq!(h.app().name, "Ada Love");
    h.press_key(Key::Char('z'), CTRL).unwrap();
    assert_eq!(h.app().name, "Ada");
    h.press_key(Key::Char('z'), CTRL).unwrap();
    assert_eq!(h.app().name, "");
    assert_eq!(h.press_key(Key::Char('z'), CTRL).unwrap(), KeyOutcome::Ignored);
    h.press_key(Key::Char('Z'), CTRL_SHIFT).unwrap();
    assert_eq!(h.app().name, "Ada");
    h.press_key(Key::Char('y'), CTRL).unwrap();
    assert_eq!(h.app().name, "Ada Love");
    typed(&mut h, "!");
    assert_eq!(
        h.press_key(Key::Char('y'), CTRL).unwrap(),
        KeyOutcome::Ignored,
        "a new edit drops the redo"
    );
}

#[test]
fn a_paste_is_one_step_and_the_caret_returns_with_the_text() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    h.focus("name").unwrap();
    typed(&mut h, "Ada");
    h.runtime_mut().platform().set_clipboard_text(" Lovelace");
    h.press_key(Key::Char('v'), CTRL).unwrap();
    assert_eq!(h.app().name, "Ada Lovelace");
    h.press_key(Key::Char('z'), CTRL).unwrap();
    assert_eq!(h.app().name, "Ada");
    let caret = h
        .runtime()
        .ui()
        .text
        .get(&zelazo_ir::NodeKey::new("name"))
        .map(|cursor| cursor.caret);
    assert_eq!(caret, Some(3));
}

#[test]
fn a_text_the_application_replaced_is_not_undone() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    h.focus("name").unwrap();
    typed(&mut h, "Ada");
    h.click("clear").unwrap();
    h.focus("name").unwrap();
    assert_eq!(h.press_key(Key::Char('z'), CTRL).unwrap(), KeyOutcome::Ignored);
    assert_eq!(h.app().name, "");
}

#[test]
fn a_field_made_read_only_is_not_undone() {
    struct Locked {
        text: String,
        read_only: bool,
    }
    impl App for Locked {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) -> Task<Msg> {
            match msg {
                Msg::Name(text) => self.text = text,
                Msg::Clear => self.read_only = true,
            }
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<Msg> {
            column(
                cx,
                "root",
                Space::Md,
                [
                    text_input(cx, "name", "Name", self.text.clone())
                        .read_only(self.read_only)
                        .build()
                        .on_input(Msg::Name),
                    button(cx, "clear", "Lock").on_press(Msg::Clear),
                ],
            )
        }
    }
    let mut h = Harness::new(Locked {
        text: String::new(),
        read_only: false,
    })
    .size(300, 200);
    h.focus("name").unwrap();
    typed(&mut h, "Ada");
    h.send(Msg::Clear);
    h.focus("name").unwrap();
    assert_eq!(h.press_key(Key::Char('z'), CTRL).unwrap(), KeyOutcome::Ignored);
    assert_eq!(h.app().text, "Ada");
}

#[test]
fn a_caret_that_only_moves_is_no_step_to_undo() {
    let mut h = Harness::new(Form::default()).size(300, 120);
    h.focus("name").unwrap();
    typed(&mut h, "ab");
    h.key(Key::Left).unwrap();
    typed(&mut h, "c");
    for key in [Key::Home, Key::End, Key::Left] {
        h.key(key).unwrap();
    }
    h.press_key(Key::Char('z'), CTRL).unwrap();
    assert_eq!(h.app().name, "ab");
    h.press_key(Key::Char('z'), CTRL).unwrap();
    assert_eq!(h.app().name, "");
}
