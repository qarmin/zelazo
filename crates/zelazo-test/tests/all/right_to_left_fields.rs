//! Hebrew in a field, an area and an editor: where the caret stands and what the selection covers. The embedded fonts
//! have no such letters, so each is drawn as the box of a missing glyph; its place is that of the real one.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Code, NodeKey, WritingDirection};
use zelazo_test::{Harness, Selector};
use zelazo_text_core::Editor;
use zelazo_widgets::{EditorInput, ElementExt, apply_input, code_editor, column, text_area, text_input};

const WORD: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";

#[derive(Clone, Debug)]
enum Msg {
    Line(String),
    Area(String),
    Code(EditorInput),
}

struct Fields {
    line: String,
    area: String,
    editor: Editor,
    wrap: bool,
    direction: WritingDirection,
}

impl App for Fields {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Line(text) => self.line = text,
            Msg::Area(text) => self.area = text,
            Msg::Code(input) => {
                apply_input(&mut self.editor, input);
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| self.fields(cx))
    }
}

impl Fields {
    fn fields(&self, cx: &ViewCx) -> Element<Msg> {
        let fields = [
            text_input(cx, "line", "Line", &*self.line).build().on_input(Msg::Line),
            text_area(cx, "area", "Area", &*self.area).build().on_input(Msg::Area),
            code_editor(cx, "code", "Code", &self.editor)
                .height(120.0)
                .wrap(self.wrap)
                .build(Msg::Code),
        ];
        column(cx, "page", Space::Md, fields)
    }
}

fn fields(text: &str, wrap: bool) -> Harness<Fields> {
    fields_in(WritingDirection::Ltr, text, wrap)
}

fn fields_in(direction: WritingDirection, text: &str, wrap: bool) -> Harness<Fields> {
    let app = Fields {
        line: text.to_owned(),
        area: text.to_owned(),
        editor: Editor::new(text),
        wrap,
        direction,
    };
    Harness::new(app).size(400, 400).allow(Code::MissingGlyph)
}

/// The left and right edges of the selection of `field`, from the left edge of its text.
fn selected(h: &mut Harness<Fields>, field: &str, text: &str) -> Vec<(f32, f32)> {
    let left = h.rect(text).expect("the text").x;
    let tree = h.tree().expect("a tree");
    let marks = [format!("{field}-selection"), format!("{field}-sel-")];
    let boxes = tree
        .nodes
        .iter()
        .filter(|node| marks.iter().any(|mark| node.key.as_str().starts_with(mark)));
    boxes
        .map(|node| (node.rect.x - left, node.rect.x + node.rect.width - left))
        .collect()
}

const FIELDS: [(&str, &str); 3] = [("line", "line-text"), ("area", "area-text"), ("code", "code-line-0")];

#[test]
fn the_caret_goes_left_as_a_word_is_typed() {
    for wrap in [false, true] {
        for (field, text) in FIELDS {
            let mut h = fields("", wrap);
            h.focus(field).unwrap();
            let caret = format!("{field}-caret");
            for (typed, letter) in WORD.chars().enumerate() {
                h.type_text(field, &letter.to_string()).unwrap();
                let from_left = h.rect(caret.as_str()).unwrap().x - h.rect(text).unwrap().x;
                assert!(from_left.abs() < 1.5, "{field} after {typed}: {from_left}");
                h.press_key(Key::Home, Modifiers::NONE).unwrap();
                let start = h.rect(caret.as_str()).unwrap().x;
                assert!(start > h.rect(text).unwrap().x + 5.0 * (typed + 1) as f32, "{field}");
                h.press_key(Key::End, Modifiers::NONE).unwrap();
            }
            h.assert_clean();
        }
    }
}

#[test]
fn a_selection_covers_the_letters_and_nothing_else() {
    for wrap in [false, true] {
        for (field, text) in FIELDS {
            let mut h = fields(WORD, wrap);
            h.focus(field).unwrap();
            h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
            let all = selected(&mut h, field, text);
            assert_eq!(all.len(), 1, "{field}: {all:?}");
            assert!(all[0].0.abs() < 1.0 && all[0].1 > 20.0, "{field}: {all:?}");

            h.press_key(Key::Home, Modifiers::NONE).unwrap();
            h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
            let first = selected(&mut h, field, text);
            assert_eq!(first.len(), 1, "{field}: {first:?}");
            let quarter = all[0].1 / 4.0;
            assert!(
                (first[0].0 - 3.0 * quarter).abs() < 1.5 && (first[0].1 - all[0].1).abs() < 1.5,
                "{field}: the first letter is the right one: {first:?} of {all:?}"
            );
            h.assert_clean();
        }
    }
}

#[test]
fn a_selection_into_a_word_of_the_other_direction_is_two_boxes() {
    for wrap in [false, true] {
        for (field, text) in FIELDS {
            let mut h = fields(&format!("ab {WORD} cd"), wrap);
            h.focus(field).unwrap();
            h.press_key(Key::Home, Modifiers::NONE).unwrap();
            for _ in 0..5 {
                h.press_key(Key::Right, Modifiers::SHIFT).unwrap();
            }
            let parts = selected(&mut h, field, text);
            let [latin, hebrew] = parts[..] else {
                panic!("{field}: {parts:?}");
            };
            assert!(latin.0.abs() < 1.0 && latin.1 + 5.0 < hebrew.0, "{field}: {parts:?}");
            h.assert_clean();
        }
    }
}

#[test]
fn in_an_area_from_the_right_the_marks_stand_on_the_text_at_its_right_edge() {
    for (field, text) in [("line", "line-text"), ("area", "area-text")] {
        let mut h = fields_in(WritingDirection::Rtl, "one two.", false);
        h.focus(field).unwrap();
        h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
        let width = h.rect(text).unwrap().width;
        let all = selected(&mut h, field, text);
        assert_eq!(all.len(), 1, "{field}: {all:?}");
        assert!((all[0].1 - width).abs() < 1.5, "{field}: {all:?} of {width}");
        let letters = all[0].1 - all[0].0;
        assert!(letters > 30.0 && letters < 100.0, "{field}: {all:?}");

        // The full stop stands left of the words, so the rightmost letter is the last one.
        let rect = h.rect(field).unwrap();
        let last = h.rect(text).unwrap().x + all[0].0 + letters * 0.95 - rect.x;
        h.click(Selector::at(field, last, 14.0)).unwrap();
        let cursor = h.runtime().ui().text[&NodeKey::new(field)];
        assert_eq!(cursor.caret, 6, "{field}: before the o of two");
        h.assert_clean();
    }
}

#[test]
fn code_runs_from_the_left_in_an_area_from_the_right() {
    for wrap in [false, true] {
        let marks = |direction| {
            let mut h = fields_in(direction, "let a = 1;\nb", wrap);
            h.focus("code").unwrap();
            h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
            h.assert_clean();
            let left = h.rect("code").unwrap().x;
            let tree = h.tree().unwrap();
            let nodes = tree.nodes.iter().filter(|node| node.key.as_str().starts_with("code-"));
            let places: Vec<_> = nodes
                .map(|node| (node.key.as_str().to_owned(), node.rect.x - left, node.rect.width))
                .collect();
            (places, h.display_list().unwrap().0.commands.len())
        };
        assert_eq!(marks(WritingDirection::Ltr), marks(WritingDirection::Rtl));
    }
}

/// Where the caret of `field` stands, from the left edge of its text, and its place in the text.
fn caret(h: &mut Harness<Fields>, field: &str, text: &str) -> (f32, usize) {
    let caret = h.rect(format!("{field}-caret").as_str()).expect("the caret").x;
    let x = caret - h.rect(text).expect("the text").x;
    let at = if field == "code" {
        h.app().editor.selections().primary().head
    } else {
        let value = if field == "line" { &h.app().line } else { &h.app().area };
        let cursor = h.runtime().ui().text.get(&NodeKey::new(field)).expect("a caret");
        value.get(..cursor.caret).expect("a char boundary").chars().count()
    };
    (x, at)
}

/// Presses `key` until the caret stays: the places it goes through, the first included.
fn walked(h: &mut Harness<Fields>, field: &str, text: &str, key: Key) -> Vec<(f32, usize)> {
    let mut places = vec![caret(h, field, text)];
    loop {
        h.press_key(key, Modifiers::NONE).expect("a key press");
        let place = caret(h, field, text);
        if places.last() == Some(&place) {
            return places;
        }
        places.push(place);
        assert!(places.len() < 50, "{field}: {places:?}");
    }
}

#[test]
fn an_arrow_moves_the_caret_the_way_it_points() {
    let mixed = format!("ab {WORD} cd");
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        for value in [WORD, mixed.as_str(), &format!("{WORD} ab {WORD}")] {
            for wrap in [false, true] {
                for (field, text) in FIELDS {
                    let mut h = fields_in(direction, value, wrap);
                    h.focus(field).unwrap();
                    let from_right = value.starts_with(WORD) || (direction == WritingDirection::Rtl && field != "code");
                    let (to_start, to_end) = if from_right {
                        (Key::Right, Key::Left)
                    } else {
                        (Key::Left, Key::Right)
                    };
                    h.press_key(Key::End, Modifiers::NONE).unwrap();
                    for (key, last) in [(to_start, 0), (to_end, value.chars().count())] {
                        let places = walked(&mut h, field, text, key);
                        let turns = places.windows(2).filter(|pair| match key {
                            Key::Left => pair[1].0 > pair[0].0 + 0.1,
                            _ => pair[1].0 < pair[0].0 - 0.1,
                        });
                        assert_eq!(turns.count(), 0, "{field} {value} {key:?}: {places:?}");
                        // A first word against the direction of its line begins in the middle of the line.
                        if last > 0 || from_right == value.starts_with(WORD) {
                            assert_eq!(places.last().unwrap().1, last, "{field} {value} {key:?}: {places:?}");
                        }
                    }
                    h.assert_clean();
                }
            }
        }
    }
}

#[test]
fn an_arrow_at_the_end_of_a_line_goes_on_to_the_next_one() {
    for wrap in [false, true] {
        for (field, text) in [FIELDS[1], FIELDS[2]] {
            let mut h = fields(&format!("{WORD}\n{WORD}"), wrap);
            h.focus(field).unwrap();
            h.press_key(Key::Home, Modifiers::CTRL).unwrap();
            let read: Vec<usize> = walked(&mut h, field, text, Key::Left)
                .iter()
                .map(|place| place.1)
                .collect();
            assert_eq!(read, (0..=9).collect::<Vec<_>>(), "{field}");
            let back: Vec<usize> = walked(&mut h, field, text, Key::Right)
                .iter()
                .map(|place| place.1)
                .collect();
            assert_eq!(back, (0..=9).rev().collect::<Vec<_>>(), "{field}");
            h.assert_clean();
        }
    }
}

#[test]
fn a_selection_is_let_go_where_the_arrow_points_and_words_follow_the_text() {
    for wrap in [false, true] {
        for (field, text) in FIELDS {
            let mut h = fields(&format!("{WORD} {WORD}"), wrap);
            h.focus(field).unwrap();
            let mut press = |key, modifiers| {
                h.press_key(key, modifiers).unwrap();
                caret(&mut h, field, text).1
            };
            press(Key::Home, Modifiers::NONE);
            // The code editor goes to where the next word begins.
            let second = if field == "code" { 5 } else { 4 };
            assert_eq!(press(Key::Left, Modifiers::CTRL), second, "{field}");
            assert_eq!(press(Key::Left, Modifiers::CTRL), 9, "{field}");
            assert_eq!(press(Key::Right, Modifiers::CTRL), 5, "{field}");
            press(Key::Right, Modifiers::SHIFT);
            assert_eq!(press(Key::Right, Modifiers::SHIFT), 3, "{field}");
            assert_eq!(press(Key::Left, Modifiers::NONE), 5, "{field}: its left end");
            press(Key::Right, Modifiers::SHIFT);
            assert_eq!(press(Key::Right, Modifiers::NONE), 4, "{field}: its right end");
            h.assert_clean();
        }
    }
}

#[test]
fn a_held_arrow_goes_through_a_wrapped_text_of_both_directions() {
    let text_of = |first: &str, second: &str| format!("{first} 12 {second}, ").repeat(14) + "\n" + first;
    for (value, direction) in [
        (text_of("one two", WORD), WritingDirection::Ltr),
        (text_of(WORD, "one two"), WritingDirection::Ltr),
        (text_of("one two", WORD), WritingDirection::Rtl),
    ] {
        let from_right = value.starts_with(WORD) || direction == WritingDirection::Rtl;
        let (forward, back) = if from_right {
            (Key::Left, Key::Right)
        } else {
            (Key::Right, Key::Left)
        };
        let mut h = fields_in(direction, &value, false);
        h.focus("area").unwrap();
        let mut hold = |start, key| {
            h.press_key(start, Modifiers::CTRL).unwrap();
            (0..value.chars().count() + 10).for_each(|_| {
                h.press_key(key, Modifiers::NONE).unwrap();
            });
            h.runtime().ui().text[&NodeKey::new("area")].caret
        };
        assert!(hold(Key::Home, forward) > value.find('\n').unwrap(), "{value}");
        assert!(hold(Key::End, back) < 10, "{value}");
        h.assert_clean();
    }
}

#[test]
fn command_and_an_arrow_go_to_that_edge() {
    for (value, left) in [(WORD, WORD.len()), ("abcd", 0)] {
        let mut h = fields(value, false);
        h.set_apple_keys(true);
        h.focus("line").unwrap();
        let mut press = |key, modifiers| {
            h.press_key(key, modifiers).unwrap();
            h.runtime().ui().text[&NodeKey::new("line")].caret
        };
        let right = value.len() - left;
        assert_eq!(press(Key::Right, Modifiers::CTRL), right);
        assert_eq!(press(Key::Left, Modifiers::CTRL), left);
    }
}
