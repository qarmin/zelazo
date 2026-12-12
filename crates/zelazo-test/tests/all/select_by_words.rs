//! A drag after a double click selects whole words and after a triple click whole lines, the clicked one kept, in a
//! plain text field and in the code editor (as egui and Slint do).

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_text_core::Editor;
use zelazo_widgets::{CODE_CHAR_WIDTH, CODE_ROW_HEIGHT, EditorInput, ElementExt, apply_input, code_editor};

const TEXT: &str = "one two three";

#[derive(Default)]
struct Field {
    value: String,
}

impl App for Field {
    type Msg = String;

    fn update(&mut self, value: String) -> Task<String> {
        self.value = value;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        zelazo_widgets::text_input(cx, "name", "Name", &self.value)
            .build()
            .on_input(|text| text)
    }
}

/// The window point over the middle of char `index` of the field's text.
fn over_field_char(h: &mut Harness<Field>, index: f32) -> (f32, f32) {
    let text = h.rect("name-text").expect("the text");
    let field = h.rect("name").expect("the field");
    let chars = TEXT.chars().count() as f32;
    (
        text.x + text.width * (index + 0.5) / chars,
        field.y + field.height / 2.0,
    )
}

fn copied<A: App>(h: &mut Harness<A>) -> Option<String> {
    h.press_key(Key::Char('c'), Modifiers::CTRL).expect("a copy");
    h.clipboard()
}

#[test]
fn a_double_click_and_drag_in_a_text_field_selects_by_whole_words() {
    let mut h = Harness::new(Field::default());
    h.type_text("name", TEXT).unwrap();
    let (x, y) = over_field_char(&mut h, 5.0);
    h.press_at(Selector::Point(x, y), Modifiers::NONE, 2).unwrap();
    let (to_x, _) = over_field_char(&mut h, 9.0);
    h.drag_to(to_x, y).unwrap();
    assert_eq!(copied(&mut h).as_deref(), Some("two three"));
    let (back_x, _) = over_field_char(&mut h, 1.0);
    h.drag_to(back_x, y).unwrap();
    h.release_at(Selector::Point(back_x, y), 2).unwrap();
    assert_eq!(copied(&mut h).as_deref(), Some("one two"), "the clicked word stays");

    h.press_at(Selector::Point(x, y), Modifiers::NONE, 1).unwrap();
    h.drag_to(to_x, y).unwrap();
    h.release_at(Selector::Point(to_x, y), 1).unwrap();
    let single = copied(&mut h).unwrap_or_default();
    assert!(
        single.len() < "two three".len(),
        "a single click drags by chars: {single:?}"
    );
    h.assert_clean();
}

struct Code {
    editor: Editor,
}

impl App for Code {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input).into_task()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        code_editor(cx, "ed", "Code", &self.editor)
            .height(180.0)
            .build(|input| input)
    }
}

fn over_code(h: &mut Harness<Code>, line: usize, column: f32) -> (f32, f32) {
    let first = h.rect("ed-line-0").expect("the first line");
    (
        first.x + (column + 0.5) * CODE_CHAR_WIDTH,
        first.y + (line as f32 + 0.5) * CODE_ROW_HEIGHT,
    )
}

#[test]
fn the_code_editor_drags_by_words_after_a_double_click_and_by_lines_after_a_triple_one() {
    let mut h = Harness::new(Code {
        editor: Editor::new("one two three\nfour five\nsix"),
    })
    .size(480, 240);
    let (x, y) = over_code(&mut h, 0, 5.0);
    h.press_at(Selector::Point(x, y), Modifiers::NONE, 2).unwrap();
    let (to_x, to_y) = over_code(&mut h, 1, 1.0);
    h.drag_to(to_x, to_y).unwrap();
    h.release_at(Selector::Point(to_x, to_y), 2).unwrap();
    assert_eq!(h.app().editor.selected_text(), "two three\nfour");

    h.press_at(Selector::Point(x, y), Modifiers::NONE, 3).unwrap();
    let (down_x, down_y) = over_code(&mut h, 1, 2.0);
    h.drag_to(down_x, down_y).unwrap();
    h.release_at(Selector::Point(down_x, down_y), 3).unwrap();
    assert_eq!(h.app().editor.selected_text(), "one two three\nfour five\n");
    h.assert_clean();
}
