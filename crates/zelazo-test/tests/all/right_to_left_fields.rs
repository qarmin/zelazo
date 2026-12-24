//! Hebrew in a field, an area and an editor: where the caret stands and what the selection covers. The embedded fonts
//! have no such letters, so each is drawn as the box of a missing glyph; its place is that of the real one.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;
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
    let app = Fields {
        line: text.to_owned(),
        area: text.to_owned(),
        editor: Editor::new(text),
        wrap,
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
            h.press_key(Key::Right, Modifiers::SHIFT).unwrap();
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
