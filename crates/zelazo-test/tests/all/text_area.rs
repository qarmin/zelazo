//! A text area through the harness: Enter starts a line, the text wraps at the box, the caret follows the wrapped
//! lines with Up, Down and a click, and a long note scrolls with the caret.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Code, Dimension, Size, TextAlign};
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

struct Verse {
    text: String,
    align: TextAlign,
    vertical: TextAlign,
}

impl App for Verse {
    type Msg = String;

    fn update(&mut self, text: String) -> Task<String> {
        self.text = text;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        let area = text_area(cx, "verse", "Verse", &self.text)
            .placeholder("Nothing yet")
            .align(self.align)
            .vertical_align(self.vertical);
        Element::container("page").child(area.build().on_input(|text| text).width(240.0).height(160.0))
    }
}

#[test]
fn an_aligned_area_has_its_caret_where_its_lines_are_and_a_press_finds_them() {
    for (align, vertical) in [
        (TextAlign::Center, TextAlign::Center),
        (TextAlign::End, TextAlign::End),
        (TextAlign::Start, TextAlign::Center),
    ] {
        let mut h = Harness::new(Verse {
            text: String::new(),
            align,
            vertical,
        })
        .size(300, 200);
        h.focus("verse").unwrap();
        h.assert_clean();
        h.type_text("verse", "one").unwrap();
        h.key(Key::Enter).unwrap();
        h.type_text("verse", "a longer line").unwrap();
        let (area, text) = (h.rect("verse").unwrap(), h.rect("verse-text").unwrap());
        let over = text.y - area.y;
        let under = area.bottom() - text.bottom();
        match vertical {
            TextAlign::Center => assert!((over - under).abs() < 1.5, "{over} {under}"),
            _ => assert!(over > under + 50.0, "{over} {under}"),
        }
        let caret = h.rect("verse-caret").unwrap();
        assert!((caret.bottom() - text.bottom()).abs() < 1.0, "{caret:?} in {text:?}");
        let ends = match align {
            TextAlign::End => text.x + text.width,
            _ => caret.x,
        };
        assert!((caret.x - ends).abs() < 2.0, "{caret:?} in {text:?}");
        h.key(Key::Up).unwrap();
        h.key(Key::Home).unwrap();
        h.press_key(Key::Home, Modifiers::CTRL).unwrap();
        let first = h.rect("verse-caret").unwrap();
        h.click(Selector::Point(first.x + 1.0, first.y + 4.0)).unwrap();
        h.type_text("verse", ">").unwrap();
        assert_eq!(h.app().text, ">one\na longer line", "{align:?}");
        h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
        h.assert_clean();
    }
}

#[test]
fn a_selection_over_many_lines_is_a_few_boxes_that_cover_them_all() {
    let lines = 40;
    let text = vec!["a line"; lines].join("\n");
    let mut h = Harness::new(Note {
        text,
        ..Note::default()
    })
    .size(300, 200);
    h.focus("note").unwrap();
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    let marks: Vec<_> = (0..lines)
        .filter_map(|line| h.rect(&*format!("note-selection-{line}")).ok())
        .collect();
    assert!(marks.len() <= 3, "{marks:?}");
    let caret = h.rect("note-caret").unwrap();
    let covered: f32 = marks.iter().map(|mark| mark.height).sum();
    assert!((covered - lines as f32 * caret.height).abs() < 1.0, "{marks:?}");
    let text = h.rect("note-text").unwrap();
    assert!((marks[0].y - text.y).abs() < 1.0, "{marks:?} from {text:?}");
    h.assert_clean();
}

#[test]
fn a_letter_in_a_long_note_paints_only_its_line_again() {
    let text = "short line\n".repeat(30);
    let mut h = Harness::new(Note { text, submitted: false }).size(300, 200);
    h.frame().unwrap();
    h.press_down((20.0, 50.0)).unwrap();
    h.release((20.0, 50.0)).unwrap();
    h.frame().unwrap();
    h.take_damage().unwrap();
    h.type_text("note", "x").unwrap();
    let (_, regions) = h.take_damage().unwrap();
    let line = h.rect("note-caret").unwrap().height;
    let painted: f32 = regions.iter().map(|region| region.height).sum();
    assert!(
        painted > 0.0 && painted < 2.5 * line,
        "{painted} of a box 100 high, a line is {line}: {regions:?}"
    );
}

#[test]
fn a_word_wider_than_the_area_goes_on_in_its_next_lines_with_the_caret_and_a_press_finds_it() {
    let mut h = Harness::new(Note::default()).size(400, 300);
    let word = "https_example_com_a_name_without_a_place_to_break_it";
    h.type_text("note", &format!("see {word} now")).unwrap();
    let area = h.rect("note").unwrap();
    press(&mut h, Key::Home);
    h.press_key(Key::Home, Modifiers::CTRL).unwrap();
    let mut rows = Vec::new();
    for caret in 0..=word.len() + 8 {
        let at = h.ime_area().unwrap().unwrap();
        assert!(
            at.x >= area.x && at.right() <= area.right(),
            "caret {caret} at {at:?} in {area:?}"
        );
        if rows.last() != Some(&at.y) {
            rows.push(at.y);
        }
        h.advance(1000);
        h.click(Selector::Point(at.x + at.width / 2.0, at.y + at.height / 2.0))
            .unwrap();
        assert_eq!(h.ime_area().unwrap(), Some(at), "a press at the caret {caret}");
        press(&mut h, Key::Right);
    }
    assert!(rows.len() >= 4, "{rows:?}");
    assert!(rows.is_sorted(), "{rows:?}");
}

/// The letters of the other lines are painted the same whatever the size of the picture they are painted from.
#[test]
fn a_letter_that_makes_the_last_line_the_widest_changes_no_pixel_of_the_lines_above() {
    let mut h = Harness::new(Note::default()).size(300, 200).scale(1.5);
    h.type_text("note", "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl").unwrap();
    for _ in 0..12 {
        h.assert_clean();
        h.type_text("note", "m").unwrap();
    }
    h.assert_clean();
}

#[test]
fn a_text_too_long_to_lay_out_is_not_put_in_and_a_warning_says_so() {
    let mut h = Harness::new(Note::default());
    h.type_text("note", "short").expect("typed");
    h.type_text("note", &"some words\n".repeat(1_600_000)).expect("tried");
    assert_eq!(h.app().text, "short");
    let failures = h.failures().expect("a frame");
    assert!(
        matches!(&*failures, [only] if only.code == Code::FieldTooLong),
        "{failures:?}"
    );
    h.type_text("note", "er").expect("typed");
    assert_eq!(h.app().text, "shorter");
}
