//! `CodeEditor::tab_width` places tab characters, and `CodeEditor::indent` says what the Tab key inserts.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{CODE_CHAR_WIDTH, EditorInput, Indent, apply_input, code_editor};

struct Code {
    editor: Editor,
    tab_width: usize,
    indent: Indent,
}

impl App for Code {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        code_editor(cx, "ed", "Code", &self.editor)
            .height(180.0)
            .tab_width(self.tab_width)
            .indent(self.indent)
            .build(|input| input)
    }
}

fn code(text: &str, tab_width: usize, indent: Indent) -> Harness<Code> {
    let mut h = Harness::new(Code {
        editor: Editor::new(text),
        tab_width,
        indent,
    })
    .size(480, 240);
    h.focus("ed").expect("the editor takes focus");
    h
}

fn caret_column(h: &mut Harness<Code>) -> f32 {
    let line = h.rect("ed-line-0").expect("the first line").x;
    let caret = h.rect("ed-caret").expect("the caret").x;
    ((caret - line) / CODE_CHAR_WIDTH).round()
}

#[test]
fn tab_inserts_spaces_up_to_the_next_stop_by_default() {
    let mut h = code("", 4, Indent::default());
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(h.app().editor.text(), "    ");
    h.type_text("ed", "ab").unwrap();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(h.app().editor.text(), "    ab  ", "from column 6 to the stop at 8");
    h.assert_clean();
}

#[test]
fn a_tab_character_reaches_the_stop_its_width_sets() {
    let mut narrow = code("", 2, Indent::Tab);
    narrow.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(narrow.app().editor.text(), "\t");
    assert_eq!(caret_column(&mut narrow), 2.0);
    narrow.type_text("ed", "abc").unwrap();
    narrow.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(caret_column(&mut narrow), 6.0, "abc from 2 to 5, the tab to 6");
    narrow.assert_clean();

    let mut wide = code("", 8, Indent::Tab);
    wide.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(caret_column(&mut wide), 8.0);
    wide.assert_clean();
}

#[test]
fn shift_tab_is_left_for_moving_the_focus() {
    let mut h = code("", 4, Indent::Spaces);
    h.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().editor.text(), "");
}
