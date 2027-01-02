//! Selected text of the code editor dragged to another place.

use std::ops::Range;

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::Cursor;
use zelazo_test::{Harness, Selector};
use zelazo_text_core::{Editor, Selection, Selections};
use zelazo_widgets::{EditorInput, apply_input, apply_read_only_input, code_editor};

struct Code {
    editor: Editor,
    read_only: bool,
}

impl App for Code {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        if self.read_only {
            apply_read_only_input(&mut self.editor, input);
        } else {
            apply_input(&mut self.editor, input);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        let editor = code_editor(cx, "ed", "Code", &self.editor)
            .height(180.0)
            .read_only(self.read_only);
        Element::container("page").child(editor.build(|input| input))
    }
}

const TEXT: &str = "one two\nthree\nfour";

fn open(selection: Range<usize>, read_only: bool) -> Harness<Code> {
    let mut editor = Editor::new(TEXT);
    editor.set_selections(Selections::single(Selection::new(selection.start, selection.end)));
    let mut h = Harness::new(Code { editor, read_only }).size(400, 240);
    h.focus("ed").expect("an editor");
    h
}

/// A window point just right of where the char `column` of a line starts.
fn at(h: &mut Harness<Code>, line: usize, column: usize) -> (f32, f32) {
    let text = h.rect(format!("ed-line-{line}")).expect("a line in view");
    (text.x + column as f32 * 7.8 + 1.5, text.y + text.height / 2.0)
}

fn state(h: &Harness<Code>) -> (String, String) {
    (h.app().editor.text(), h.app().editor.selected_text())
}

fn is(text: &str, selected: &str) -> (String, String) {
    (text.to_owned(), selected.to_owned())
}

#[test]
fn selected_text_moves_where_it_is_dropped_and_one_undo_brings_it_back() {
    let mut h = open(0..4, false);
    let (from, to) = (at(&mut h, 0, 1), at(&mut h, 2, 0));
    h.press_down(Selector::Point(from.0, from.1)).unwrap();
    assert_eq!(state(&h).1, "one ", "the press keeps the selection");
    h.rect("ed-drop").unwrap_err();
    h.drag_to(to.0, to.1).unwrap();
    assert_eq!(h.cursor(), Cursor::Move);
    let mark = h.rect("ed-drop").unwrap();
    assert!((mark.x - to.0).abs() < 4.0 && (mark.y..mark.y + mark.height).contains(&to.1));
    h.release(Selector::Point(to.0, to.1)).unwrap();
    assert_eq!(state(&h), is("two\nthree\none four", "one "));
    h.rect("ed-drop").unwrap_err();
    assert_ne!(h.cursor(), Cursor::Move);
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(state(&h), is(TEXT, "one "));
}

#[test]
fn with_ctrl_held_at_the_release_the_text_is_copied() {
    let mut h = open(0..3, false);
    let (from, to) = (at(&mut h, 0, 1), at(&mut h, 1, 0));
    h.press_down(Selector::Point(from.0, from.1)).unwrap();
    h.drag_to(to.0, to.1).unwrap();
    h.set_modifiers(Modifiers::CTRL);
    h.release(Selector::Point(to.0, to.1)).unwrap();
    assert_eq!(state(&h), is("one two\nonethree\nfour", "one"));
}

#[test]
fn a_press_that_stays_or_shakes_puts_the_caret_there() {
    for shake in [0.0, 2.0] {
        let mut h = open(0..7, false);
        let from = at(&mut h, 0, 4);
        h.press_down(Selector::Point(from.0 - 3.0, from.1)).unwrap();
        if shake > 0.0 {
            h.drag_to(from.0 - 3.0 - shake, from.1).unwrap();
        }
        h.release(Selector::Point(from.0 - 3.0 - shake, from.1)).unwrap();
        assert_eq!(state(&h), is(TEXT, ""));
        assert_eq!(h.app().editor.selections().primary(), Selection::caret(4));
        // The next drag selects again.
        let to = at(&mut h, 0, 7);
        h.press_down(Selector::Point(from.0, from.1)).unwrap();
        h.drag_to(to.0, to.1).unwrap();
        h.release(Selector::Point(to.0, to.1)).unwrap();
        assert_eq!(state(&h), is(TEXT, "two"));
    }
}

#[test]
fn escape_and_a_drop_into_itself_leave_the_text() {
    let mut h = open(0..7, false);
    let (from, inside, out) = (at(&mut h, 0, 1), at(&mut h, 0, 5), at(&mut h, 2, 2));
    h.press_down(Selector::Point(from.0, from.1)).unwrap();
    h.drag_to(inside.0, inside.1).unwrap();
    assert_eq!(h.cursor(), Cursor::NotAllowed);
    h.release(Selector::Point(inside.0, inside.1)).unwrap();
    assert_eq!(state(&h), is(TEXT, "one two"));

    h.press_down(Selector::Point(from.0, from.1)).unwrap();
    h.drag_to(out.0, out.1).unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.rect("ed-drop").unwrap_err();
    h.release(Selector::Point(out.0, out.1)).unwrap();
    assert_eq!(state(&h), is(TEXT, "one two"));
}

#[test]
fn beside_the_selected_letters_and_in_a_read_only_editor_a_press_selects_anew() {
    for (selection, from, read_only) in [(0..3, (0, 3), false), (8..13, (0, 1), false), (0..7, (0, 4), true)] {
        let mut h = open(selection, read_only);
        let from = at(&mut h, from.0, from.1);
        h.press_down(Selector::Point(from.0, from.1)).unwrap();
        assert_eq!(state(&h), is(TEXT, ""));
        h.release(Selector::Point(from.0, from.1)).unwrap();
    }
    // Right of the end of a line inside the selection, and on its number.
    for x in [300.0, 10.0] {
        let mut h = open(0..14, false);
        let y = at(&mut h, 1, 0).1;
        h.press_down(Selector::Point(x, y)).unwrap();
        assert_eq!(state(&h).1, "", "at {x}");
    }
}
