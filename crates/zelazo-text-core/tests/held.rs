//! Selected text held by the pointer and dropped elsewhere.

use zelazo_text_core::{Editor, Position, Selection, Selections};

fn selected(text: &str, from: usize, to: usize) -> Editor {
    let mut editor = Editor::new(text);
    editor.set_selections(Selections::single(Selection::new(from, to)));
    editor
}

fn at(line: usize, column: usize) -> Position {
    Position { line, column }
}

fn dragged(mut editor: Editor, from: Position, to: Position, copies: bool) -> Editor {
    editor.hold_selected(from);
    editor.drag_caret(to);
    editor.drop_held(copies);
    editor
}

#[test]
fn held_text_moves_forward_and_back_and_one_undo_brings_it_back() {
    let mut editor = dragged(selected("one two\nthree", 0, 4), at(0, 1), at(1, 5), false);
    assert_eq!(
        (editor.text().as_str(), editor.selected_text().as_str()),
        ("two\nthreeone ", "one ")
    );
    assert!(editor.undo());
    assert_eq!(
        (editor.text().as_str(), editor.selected_text().as_str()),
        ("one two\nthree", "one ")
    );
    assert!(editor.redo());
    assert_eq!(editor.selected_text(), "one ");

    // Over several lines and a letter of more than one byte.
    let editor = dragged(selected("a\nżó\nc", 2, 5), at(1, 1), at(0, 0), false);
    assert_eq!(
        (editor.text().as_str(), editor.selected_text().as_str()),
        ("żó\na\nc", "żó\n")
    );
}

#[test]
fn a_copy_leaves_the_text_and_may_stand_beside_it() {
    let editor = dragged(selected("one two", 0, 3), at(0, 1), at(0, 3), true);
    assert_eq!(editor.text(), "oneone two");
    assert_eq!(editor.selections().primary().range(), 3..6);
}

#[test]
fn text_dropped_into_itself_or_at_its_edge_changes_nothing() {
    for to in [0, 2, 3] {
        let editor = dragged(selected("one two", 0, 3), at(0, 1), at(0, to), false);
        assert_eq!((editor.text().as_str(), editor.revision()), ("one two", 0));
        assert_eq!(editor.selected_text(), "one");
    }
}

#[test]
fn a_press_that_stays_puts_the_caret_there() {
    let mut editor = selected("one two", 0, 7);
    editor.hold_selected(at(0, 4));
    assert!(editor.holds_selected() && !editor.moves_selected());
    editor.drag_caret(at(0, 4));
    assert_eq!(editor.selected_text(), "one two");
    editor.drop_held(false);
    assert_eq!(editor.selections().primary(), Selection::caret(4));
}

#[test]
fn what_is_typed_or_given_up_meanwhile_ends_the_hold() {
    let mut editor = selected("one two", 0, 3);
    editor.hold_selected(at(0, 1));
    editor.drag_caret(at(0, 7));
    assert_eq!(editor.drop_place(), Some(at(0, 7)));
    editor.let_go_of_held();
    editor.drop_held(false);
    assert_eq!(
        (editor.text().as_str(), editor.selected_text().as_str()),
        ("one two", "one")
    );

    editor.hold_selected(at(0, 1));
    editor.insert("x");
    assert!(!editor.holds_selected());
    editor.drop_held(false);
    assert_eq!(editor.text(), "x two");

    let mut carets = selected("one two", 0, 0);
    carets.hold_selected(at(0, 2));
    assert!(!carets.holds_selected());
    assert_eq!(carets.selections().primary(), Selection::caret(2));
}
