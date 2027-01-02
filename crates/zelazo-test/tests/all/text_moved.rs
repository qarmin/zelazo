//! Selected text dragged to another place of its field, or into another field.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Cursor, TextAlign};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, Span, column, selectable_text, text_area, text_input};

const WORDS: &str = "one two three";

struct Form {
    name: String,
    city: String,
    notes: String,
    most: u32,
    fixed: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    City(String),
    Notes(String),
    Most(u32),
    Fixed,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(text) => self.name = text,
            Msg::City(text) => self.city = text,
            Msg::Notes(text) => self.notes = text,
            Msg::Most(chars) => self.most = chars,
            Msg::Fixed => self.fixed = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let name = text_input(cx, "name", "Name", &self.name).read_only(self.fixed);
        let city = text_input(cx, "city", "City", &self.city).max_chars(self.most);
        column(
            cx,
            "form",
            Space::Md,
            [
                name.build().on_input(Msg::Name),
                city.build().on_input(Msg::City),
                text_area(cx, "notes", "Notes", &self.notes)
                    .build()
                    .on_input(Msg::Notes),
                selectable_text(cx, "message", &[Span::plain("Saved as draft")]),
            ],
        )
    }
}

fn form() -> Harness<Form> {
    Harness::new(Form {
        name: WORDS.to_owned(),
        city: "Gdynia".to_owned(),
        notes: "first\nsecond".to_owned(),
        most: 0,
        fixed: false,
    })
}

fn app(h: &Harness<Form>) -> (&str, &str, &str) {
    let form = h.app();
    (&form.name, &form.city, &form.notes)
}

/// Selects the chars `from` to `to` of a field by keys; the window point of the edge the caret is at.
fn select(h: &mut Harness<Form>, field: &str, from: usize, to: usize) -> (f32, f32) {
    h.focus(field).expect("the field is there");
    h.press_key(Key::Home, Modifiers::CTRL).expect("the field is there");
    for _ in 0..from {
        h.press_key(Key::Right, Modifiers::NONE).expect("the field is there");
    }
    for _ in from..to {
        h.press_key(Key::Right, Modifiers::SHIFT).expect("the field is there");
    }
    let caret = h.rect(format!("{field}-caret")).expect("a caret");
    (caret.x, caret.y + caret.height / 2.0)
}

/// Presses the text just selected a little before its end `at`, and drags it to `to`.
fn drag(h: &mut Harness<Form>, (x, y): (f32, f32), to: (f32, f32)) {
    h.press_down(Selector::Point(x - 3.0, y)).expect("the field is there");
    h.drag_to(x - 2.0, y).expect("the field is there");
    h.drag_to(to.0, to.1).expect("the field is there");
}

fn let_go(h: &mut Harness<Form>, (x, y): (f32, f32)) {
    h.release(Selector::Point(x, y)).expect("the field is there");
}

#[test]
fn a_selected_word_goes_where_it_is_dragged_and_stays_selected() {
    let mut h = form();
    let end = select(&mut h, "name", 0, 13);
    let word = select(&mut h, "name", 0, 4);
    drag(&mut h, word, end);
    assert_eq!(app(&h).0, WORDS, "nothing before the release");
    assert_eq!(h.cursor(), Cursor::Move);
    let mark = h.rect("name-drop").expect("a mark where it goes");
    assert!((mark.x - end.0).abs() < 1.0, "{mark:?} {end:?}");
    let_go(&mut h, end);
    assert_eq!(app(&h).0, "two threeone ");
    assert!(h.rect("name-drop").is_err(), "no mark is left");
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    assert_eq!(h.clipboard().as_deref(), Some("one "));
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(app(&h).0, WORDS, "one step to take back");

    let start = select(&mut h, "name", 0, 0);
    let word = select(&mut h, "name", 8, 13);
    drag(&mut h, word, start);
    let_go(&mut h, start);
    assert_eq!(app(&h).0, "threeone two ");
    h.assert_clean();
}

#[test]
fn with_ctrl_held_the_text_is_copied_and_dropped_on_itself_it_stays() {
    let mut h = form();
    let end = select(&mut h, "name", 0, 13);
    let word = select(&mut h, "name", 0, 3);
    drag(&mut h, word, end);
    h.set_modifiers(Modifiers::CTRL);
    assert_eq!(h.cursor(), Cursor::Copy);
    let_go(&mut h, end);
    assert_eq!(app(&h).0, "one two threeone");
    h.set_modifiers(Modifiers::NONE);

    let inside = select(&mut h, "name", 0, 2);
    let word = select(&mut h, "name", 0, 7);
    drag(&mut h, word, inside);
    assert_eq!(h.cursor(), Cursor::NotAllowed);
    let_go(&mut h, inside);
    assert_eq!(app(&h).0, "one two threeone");
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    assert_eq!(h.clipboard().as_deref(), Some("one two"), "still selected");
}

#[test]
fn a_press_that_stays_on_the_selection_puts_the_caret_there() {
    let mut h = form();
    let (x, y) = select(&mut h, "name", 0, 7);
    h.press_down(Selector::Point(x, y)).unwrap();
    h.release(Selector::Point(x, y)).unwrap();
    h.press_key(Key::Char('x'), Modifiers::NONE).unwrap();
    assert_eq!(app(&h).0, "one twox three");
}

#[test]
fn text_goes_into_another_field_whole_or_not_at_all() {
    let mut h = form();
    let line = select(&mut h, "notes", 6, 6);
    let end = select(&mut h, "city", 0, 6);
    let word = select(&mut h, "name", 3, 7);
    drag(&mut h, word, line);
    h.rect("notes-drop").unwrap();
    let_go(&mut h, line);
    assert_eq!(app(&h), ("one three", "Gdynia", "first\n twosecond"));
    h.press_key(Key::Char('!'), Modifiers::NONE).unwrap();
    assert_eq!(app(&h).2, "first\n!second", "the field it went to has the focus");

    h.send(Msg::Most(8));
    let word = select(&mut h, "name", 0, 9);
    drag(&mut h, word, end);
    let_go(&mut h, end);
    assert_eq!(app(&h).1, "Gdyniaon", "as much as fits");
    assert_eq!(app(&h).0, "one three", "nothing is lost");
}

#[test]
fn a_text_that_cannot_be_changed_gives_a_copy_and_takes_nothing() {
    let mut h = form();
    h.send(Msg::Fixed);
    let end = select(&mut h, "city", 0, 6);
    let word = select(&mut h, "name", 3, 7);
    drag(&mut h, word, end);
    assert_eq!(h.cursor(), Cursor::Copy);
    let_go(&mut h, end);
    assert_eq!(app(&h), (WORDS, "Gdynia two", "first\nsecond"));

    let into = select(&mut h, "name", 0, 0);
    let word = select(&mut h, "city", 0, 6);
    drag(&mut h, word, into);
    assert_eq!(h.cursor(), Cursor::NotAllowed);
    let_go(&mut h, into);
    assert_eq!(app(&h), (WORDS, "Gdynia two", "first\nsecond"));
}

#[test]
fn escape_and_a_press_taken_away_leave_the_text_where_it_was() {
    let mut h = form();
    let end = select(&mut h, "name", 0, 13);
    let word = select(&mut h, "name", 0, 4);
    drag(&mut h, word, end);
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.rect("name-drop").unwrap_err();
    let_go(&mut h, end);
    assert_eq!(app(&h).0, WORDS);

    let word = select(&mut h, "name", 0, 4);
    drag(&mut h, word, end);
    h.cancel_press();
    h.rect("name-drop").unwrap_err();
    assert_eq!(app(&h).0, WORDS);
}

#[test]
fn a_message_that_can_be_selected_is_dragged_into_a_field() {
    let mut h = form();
    let end = select(&mut h, "city", 0, 6);
    let message = h.rect("message").unwrap();
    let at = (message.x + 10.0, message.y + message.height / 2.0);
    h.click_times(Selector::Point(at.0, at.1), 2).unwrap();
    h.press_down(Selector::Point(at.0, at.1)).unwrap();
    h.drag_to(end.0, end.1).unwrap();
    let_go(&mut h, end);
    assert_eq!(app(&h).1, "GdyniaSaved");
}

#[test]
fn the_place_is_marked_over_the_dots_of_a_password_and_in_an_aligned_field() {
    struct Aligned(String);

    impl App for Aligned {
        type Msg = String;

        fn update(&mut self, text: String) -> Task<String> {
            self.0 = text;
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<String> {
            let from = text_input(cx, "from", "From", "word").build();
            let to = text_input(cx, "to", "To", &self.0)
                .masked(true)
                .align(TextAlign::End)
                .build()
                .on_input(|text| text);
            column(cx, "form", Space::Md, [from.on_input(|text| text), to])
        }
    }

    let mut h = Harness::new(Aligned("secret".to_owned()));
    h.focus("from").unwrap();
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    let from = h.rect("from-selection").unwrap();
    let text = h.rect("to-text").unwrap();
    let y = text.y + text.height / 2.0;
    h.press_down(Selector::Point(from.x + 2.0, from.y + 5.0)).unwrap();
    h.drag_to(text.x + text.width / 2.0, y).unwrap();
    let mark = h.rect("to-drop").unwrap();
    assert!((mark.x - text.x - text.width / 2.0).abs() < 1.5, "{mark:?} {text:?}");
    h.cancel_press();
}
