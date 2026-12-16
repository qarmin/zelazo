use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Capitalize, InputMode, Role};
use zelazo_test::{Harness, HarnessError, KeyOutcome};
use zelazo_widgets::{ElementExt, button, column, label, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    City(String),
    Letter(char),
    Backspace,
    Enter,
    Hide,
    Submitted(String),
    Other,
}

#[derive(Default)]
struct Form {
    name: String,
    city: String,
    submitted: Vec<String>,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(text) => self.name = text,
            Msg::City(text) => self.city = text,
            Msg::Letter(letter) => return Task::type_text(letter.to_string()),
            Msg::Backspace => return Task::press_key(Key::Backspace, Modifiers::NONE),
            Msg::Enter => {
                return Task::batch([Task::press_key(Key::Enter, Modifiers::NONE), Task::blur()]);
            }
            Msg::Hide => return Task::blur(),
            Msg::Submitted(text) => self.submitted.push(text),
            Msg::Other => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut rows = vec![
            text_input(cx, "name", "Name", self.name.clone())
                .build()
                .capitalize(Capitalize::Sentences)
                .on_input(Msg::Name)
                .on_submit(|text| Msg::Submitted(text.to_owned())),
            text_input(cx, "city", "City", self.city.clone())
                .build()
                .input_mode(InputMode::Digits)
                .on_input(Msg::City),
            button(cx, "other", "Other").on_press(Msg::Other),
        ];
        if let Some(focused) = cx.focused().filter(|focused| focused.takes_text) {
            rows.push(label("mode", format!("{:?}", focused.input_mode)));
            rows.push(label("capital", focused.capital.to_string()));
            let key = |name: &str, label: &str, msg: Msg| button(cx, name, label).on_press(msg).keeps_focus();
            rows.push(column(
                cx,
                "keyboard",
                Space::Sm,
                [
                    key("key_a", "a", Msg::Letter('a')),
                    key("key_b", "b", Msg::Letter('b')),
                    key("key_backspace", "Backspace", Msg::Backspace),
                    key("key_enter", "Enter", Msg::Enter),
                    key("key_hide", "Hide", Msg::Hide),
                ],
            ));
        }
        column(cx, "root", Space::Md, rows)
    }
}

#[test]
fn keys_of_an_on_screen_keyboard_type_into_the_field_that_keeps_the_focus() {
    let mut ui = Harness::new(Form::default()).size(320, 480);
    assert!(matches!(ui.resolve("keyboard"), Err(HarnessError::NoSuchNode(_))));
    ui.click("name").unwrap();
    ui.resolve("keyboard").unwrap();
    ui.click("key_a").unwrap();
    ui.click("key_b").unwrap();
    ui.click("key_a").unwrap();
    assert_eq!(ui.app().name, "aba");
    assert_eq!(
        ui.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("name")
    );
    ui.click("key_backspace").unwrap();
    assert_eq!(ui.app().name, "ab");
    ui.click("city").unwrap();
    ui.click("key_b").unwrap();
    assert_eq!((ui.app().name.as_str(), ui.app().city.as_str()), ("ab", "b"));
    assert_eq!(ui.text("mode").as_deref(), Some("Digits"));
    ui.click("name").unwrap();
    ui.resolve("keyboard").unwrap();
    assert_eq!(ui.text("mode").as_deref(), Some("Text"));
    ui.click("key_enter").unwrap();
    assert_eq!(ui.app().submitted, ["ab"]);
    assert!(
        matches!(ui.resolve("keyboard"), Err(HarnessError::NoSuchNode(_))),
        "Enter puts the keyboard away"
    );
    ui.click("name").unwrap();
    ui.click("key_hide").unwrap();
    assert_eq!(ui.runtime().ui().focus, None);
    assert!(matches!(ui.resolve("keyboard"), Err(HarnessError::NoSuchNode(_))));
    ui.click("name").unwrap();
    ui.click("key_a").unwrap();
    assert_eq!(ui.app().name, "aba");
    ui.assert_clean();
}

#[test]
fn the_keyboard_types_at_the_caret_and_goes_when_the_focus_leaves_the_fields() {
    let mut ui = Harness::new(Form::default()).size(320, 480);
    ui.type_text("name", "xy").unwrap();
    ui.key(Key::Left).unwrap();
    ui.click("key_a").unwrap();
    assert_eq!(ui.app().name, "xay");
    ui.click("other").unwrap();
    assert!(matches!(ui.resolve("keyboard"), Err(HarnessError::NoSuchNode(_))));
    assert_eq!(ui.app().name, "xay");
}

#[test]
fn tab_passes_the_keys_by_and_a_key_is_no_text_field_for_the_view() {
    let mut ui = Harness::new(Form::default()).size(320, 480);
    ui.click("city").unwrap();
    assert_eq!(ui.key(Key::Tab).unwrap(), KeyOutcome::FocusMoved("other".into()));
    assert_eq!(ui.key(Key::Tab).unwrap(), KeyOutcome::FocusMoved("name".into()));
    let tree = ui.tree().unwrap();
    let key = tree.nodes.iter().find(|node| node.key.as_str() == "key_a").unwrap();
    assert!(key.interactive && !key.focusable && key.role == Role::Button);
}

fn capital(ui: &mut Harness<Form>) -> Option<String> {
    ui.resolve("capital").ok()?;
    ui.text("capital")
}

#[test]
fn a_field_with_sentences_offers_a_capital_at_its_start_and_after_a_sentence() {
    let mut ui = Harness::new(Form::default()).size(320, 480);
    ui.click("name").unwrap();
    assert_eq!(capital(&mut ui).as_deref(), Some("true"));
    ui.click("key_a").unwrap();
    assert_eq!(
        capital(&mut ui).as_deref(),
        Some("false"),
        "the frame after the letter already knows"
    );
    ui.type_text("name", ". ").unwrap();
    assert_eq!(ui.app().name, "a. ");
    assert_eq!(capital(&mut ui).as_deref(), Some("true"));
    ui.key(Key::Left).unwrap();
    assert_eq!(
        capital(&mut ui).as_deref(),
        Some("false"),
        "the text before the caret counts"
    );
    ui.click("city").unwrap();
    assert_eq!(
        capital(&mut ui).as_deref(),
        Some("false"),
        "a field without Capitalize never asks"
    );
    ui.assert_clean();
}
