//! The primary selection: text selected in one field is pasted by a middle click into another, the clipboard untouched.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, HarnessError, Selector};
use zelazo_widgets::{ElementExt, column, text_area, text_input};

#[derive(Clone, Debug)]
enum Msg {
    First(String),
    Second(String),
    Secret(String),
    Note(String),
    Middle,
    Selected(Option<String>),
}

#[derive(Default)]
struct Form {
    first: String,
    second: String,
    secret: String,
    note: String,
    locked: bool,
    middle_listens: bool,
    middles: usize,
    selected: Option<String>,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::First(text) => self.first = text,
            Msg::Second(text) => self.second = text,
            Msg::Secret(text) => self.secret = text,
            Msg::Note(text) => self.note = text,
            Msg::Middle => {
                self.middles += 1;
                return Task::read_primary_selection(Msg::Selected);
            }
            Msg::Selected(text) => self.selected = text,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let second = text_input(cx, "second", "Second", self.second.clone())
            .read_only(self.locked)
            .build()
            .on_input(Msg::Second);
        let second = if self.middle_listens {
            second.on_middle_press(|_| Msg::Middle)
        } else {
            second
        };
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "first", "First", self.first.clone())
                    .build()
                    .on_input(Msg::First),
                second,
                text_input(cx, "secret", "Secret", self.secret.clone())
                    .masked(true)
                    .build()
                    .on_input(Msg::Secret),
                text_area(cx, "note", "Note", self.note.clone())
                    .build()
                    .on_input(Msg::Note),
            ],
        )
    }
}

fn form() -> Harness<Form> {
    Harness::new(Form {
        first: "one two".to_owned(),
        second: "ab".to_owned(),
        secret: "hunter2 x".to_owned(),
        ..Form::default()
    })
    .size(400, 400)
}

fn at_end_of(h: &mut Harness<Form>, text: &str) -> Result<Selector, HarnessError> {
    let rect = h.rect(text)?;
    Ok(Selector::Point(rect.right() - 1.0, rect.y + rect.height / 2.0))
}

#[test]
fn a_word_selected_by_a_double_click_is_pasted_where_the_middle_button_clicks() {
    let mut h = form();
    h.set_clipboard("kept");
    let end = at_end_of(&mut h, "first-text").unwrap();
    h.click_times(end, 2).unwrap();
    assert_eq!(h.primary_selection().as_deref(), Some("two"));
    let end = at_end_of(&mut h, "second-text").unwrap();
    h.middle_click(end).unwrap();
    assert_eq!(h.app().second, "abtwo");
    h.type_text("second", "!").unwrap();
    assert_eq!(h.app().second, "abtwo!", "the caret stands after what was pasted");
    assert_eq!(h.clipboard().as_deref(), Some("kept"));
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().second, "ab", "a paste is one step of undo");
}

#[test]
fn the_keys_offer_a_selection_and_tab_into_a_field_does_not() {
    let mut h = form();
    h.set_primary_selection("from elsewhere");
    h.key(Key::Tab).unwrap();
    assert_eq!(h.primary_selection().as_deref(), Some("from elsewhere"));
    h.key(Key::End).unwrap();
    assert_eq!(h.primary_selection().as_deref(), Some("from elsewhere"));
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    assert_eq!(h.primary_selection().as_deref(), Some("o"));
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    assert_eq!(h.primary_selection().as_deref(), Some("one two"));
}

#[test]
fn a_line_field_joins_the_lines_and_a_text_area_keeps_them() {
    let mut h = form();
    h.set_primary_selection("x\ny");
    h.middle_click("note").unwrap();
    assert_eq!(h.app().note, "x\ny");
    let end = at_end_of(&mut h, "second-text").unwrap();
    h.middle_click(end).unwrap();
    assert_eq!(h.app().second, "abxy");
}

#[test]
fn a_read_only_field_and_an_empty_selection_paste_nothing() {
    let mut h = form();
    h.middle_click("second").unwrap();
    assert_eq!(h.app().second, "ab");
    assert_eq!(h.runtime().ui().focus, None, "nothing to paste, nothing happens");
    h.set_primary_selection("x");
    let mut locked = Harness::new(Form {
        second: "ab".to_owned(),
        locked: true,
        ..Form::default()
    });
    locked.set_primary_selection("x");
    locked.middle_click("second").unwrap();
    assert_eq!(locked.app().second, "ab");
}

#[test]
fn a_node_that_listens_for_the_middle_button_keeps_it_and_can_read_the_selection() {
    let mut h = Harness::new(Form {
        second: "ab".to_owned(),
        middle_listens: true,
        ..Form::default()
    });
    h.set_primary_selection("x");
    h.middle_click("second").unwrap();
    assert_eq!((h.app().middles, h.app().second.as_str()), (1, "ab"));
    h.settle();
    assert_eq!(h.app().selected.as_deref(), Some("x"));
}

#[test]
fn a_secret_never_leaves_its_field() {
    let mut h = form();
    h.set_clipboard("kept");
    h.set_primary_selection("kept too");
    h.focus("secret").unwrap();
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().secret, "hunter2 x", "a cut would lose it");
    let end = at_end_of(&mut h, "secret-text").unwrap();
    h.click_times(end, 2).unwrap();
    let cursor = h.runtime().ui().text[&"secret".into()];
    assert_eq!(
        (cursor.anchor, cursor.caret),
        (0, 9),
        "a double click takes it whole: it does not tell where its words end"
    );
    assert_eq!(h.clipboard().as_deref(), Some("kept"));
    assert_eq!(h.primary_selection().as_deref(), Some("kept too"));
}
