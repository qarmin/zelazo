//! A text area through the harness: Enter starts a line, the text wraps at the box, the caret follows the wrapped
//! lines with Up, Down and a click, and a long note scrolls with the caret.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, Size};
use zelazo_test::{Harness, KeyOutcome, Selector};
use zelazo_widgets::{ElementExt, text_area};

#[derive(Default)]
struct Note {
    text: String,
    submitted: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Edited(String),
    Submitted,
}

impl App for Note {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Edited(text) => self.text = text,
            Msg::Submitted => self.submitted = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let area = text_area(cx, "note", "Note", self.text.clone())
            .placeholder("Write a note")
            .build()
            .map_node(|mut node| {
                node.layout.size = Size {
                    width: Dimension::Px(160.0),
                    height: Dimension::Px(100.0),
                };
                node
            })
            .on_input(Msg::Edited)
            .on_submit(|_| Msg::Submitted);
        Element::container("root").child(area)
    }
}

fn press(h: &mut Harness<Note>, key: Key) -> KeyOutcome<Msg> {
    h.press_key(key, Modifiers::NONE).expect("a key")
}

#[test]
fn enter_starts_a_line_and_the_caret_moves_by_the_wrapped_lines() {
    let mut h = Harness::new(Note::default()).size(300, 200);
    assert_eq!(h.text("note-text").as_deref(), Some("Write a note"));
    h.type_text("note", "first").unwrap();
    assert_eq!(press(&mut h, Key::Enter), KeyOutcome::Edited);
    h.type_text("note", "second line that is long enough to wrap").unwrap();
    assert_eq!(h.app().text, "first\nsecond line that is long enough to wrap");
    assert!(!h.app().submitted, "Enter in an area is a new line, not a submit");
    let (text, caret) = (h.rect("note-text").unwrap(), h.rect("note-caret").unwrap());
    assert!(
        text.height > 3.0 * caret.height - 1.0,
        "wrapped into three lines or more: {text:?}"
    );
    assert!(
        caret.y > text.y + 1.5 * caret.height,
        "the caret is on a lower line: {caret:?}"
    );
    press(&mut h, Key::Up);
    press(&mut h, Key::Up);
    let up = h.rect("note-caret").unwrap();
    assert!(up.y < caret.y, "{up:?}");
    press(&mut h, Key::Up);
    press(&mut h, Key::Up);
    assert_eq!(press(&mut h, Key::Up), KeyOutcome::CaretMoved);
    h.type_text("note", ">").unwrap();
    assert!(
        h.app().text.starts_with(">first\n"),
        "Up from the first line goes to the start"
    );
    h.click(Selector::Point(text.x + 1.0, text.y + caret.height * 1.5))
        .unwrap();
    h.type_text("note", "<").unwrap();
    assert!(h.app().text.starts_with(">first\n<second"), "{}", h.app().text);
    h.assert_clean();
}

#[test]
fn a_long_note_scrolls_with_its_caret() {
    let mut h = Harness::new(Note::default()).size(300, 200);
    h.type_text("note", "one").unwrap();
    for line in ["two", "three", "four", "five", "six", "seven"] {
        press(&mut h, Key::Enter);
        h.type_text("note", line).unwrap();
    }
    let (area, caret) = (h.rect("note").unwrap(), h.rect("note-caret").unwrap());
    assert!(caret.bottom() <= area.bottom() + 0.5, "{caret:?} in {area:?}");
    assert!(caret.y >= area.y, "{caret:?} in {area:?}");
    h.assert_clean();
}
