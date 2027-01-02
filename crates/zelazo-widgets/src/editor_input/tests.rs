use super::*;

#[test]
fn a_read_only_editor_selects_and_copies_but_keeps_its_text() {
    let mut editor = Editor::new("line one\nline two");
    for input in [
        EditorInput::Text("x".to_owned()),
        EditorInput::Key(Key::Backspace, Modifiers::NONE),
        EditorInput::Key(Key::Enter, Modifiers::NONE),
    ] {
        assert!(!apply_read_only_input(&mut editor, input).changed);
    }
    apply_read_only_input(&mut editor, EditorInput::Key(Key::End, Modifiers::SHIFT));
    let cut = apply_read_only_input(&mut editor, EditorInput::Key(Key::Char('x'), Modifiers::CTRL));
    assert_eq!(cut.copied.as_deref(), Some("line one"));
    assert_eq!(editor.buffer().text(), "line one\nline two");
}

#[test]
fn home_goes_to_the_text_of_an_indented_line_and_then_to_its_start() {
    let mut editor = Editor::new("    one two");
    let mut home = |modifiers| {
        apply_key(&mut editor, Key::Home, modifiers);
        (editor.selections().primary().head, editor.selected_text())
    };
    assert_eq!(home(Modifiers::NONE), (4, String::new()));
    assert_eq!(home(Modifiers::NONE), (0, String::new()));
    assert_eq!(home(Modifiers::SHIFT), (4, "    ".to_owned()));
    assert_eq!(home(Modifiers::SHIFT), (0, String::new()));
}

#[test]
fn only_what_was_selected_on_purpose_is_handed_over() {
    let mut editor = Editor::new("one two");
    let at = |column| Position { line: 0, column };
    let mut selected = |input| apply_input(&mut editor, input).selected;
    assert_eq!(selected(EditorInput::SelectWord(at(1))).as_deref(), Some("one"));
    assert_eq!(selected(EditorInput::Key(Key::Left, Modifiers::NONE)), None);
    let press = EditorInput::Pointer {
        position: at(0),
        extend: false,
    };
    assert_eq!(selected(press), None);
    assert_eq!(selected(EditorInput::Drag(at(2))), None, "not over yet");
    assert_eq!(selected(EditorInput::DragDone { copies: false }).as_deref(), Some("on"));
    assert_eq!(
        selected(EditorInput::Key(Key::Right, Modifiers::SHIFT)).as_deref(),
        Some("one")
    );
    assert_eq!(
        selected(EditorInput::Key(Key::Char('a'), Modifiers::CTRL)).as_deref(),
        Some("one two")
    );
    assert_eq!(
        selected(EditorInput::Key(Key::Char('c'), Modifiers::CTRL)),
        None,
        "that is the clipboard's"
    );
}

fn press(editor: &mut Editor, key: Key) {
    apply_key(editor, key, Modifiers::NONE);
}

#[test]
fn typing_enter_and_backspace_edit_the_text() {
    let mut editor = Editor::new("");
    for key in [
        Key::Char('h'),
        Key::Char('i'),
        Key::Enter,
        Key::Char('x'),
        Key::Backspace,
    ] {
        press(&mut editor, key);
    }
    assert_eq!(editor.text(), "hi\n");
}

#[test]
fn ctrl_z_undoes_and_ctrl_shift_z_redoes() {
    let mut editor = Editor::new("");
    press(&mut editor, Key::Char('a'));
    apply_key(&mut editor, Key::Char('z'), Modifiers::CTRL);
    assert_eq!(editor.text(), "");
    apply_key(
        &mut editor,
        Key::Char('z'),
        Modifiers {
            shift: true,
            ctrl: true,
            ..Modifiers::NONE
        },
    );
    assert_eq!(editor.text(), "a");
}

#[test]
fn shift_arrows_select_and_ctrl_a_selects_everything() {
    let mut editor = Editor::new("one two");
    apply_key(&mut editor, Key::Right, Modifiers::SHIFT);
    apply_key(&mut editor, Key::Right, Modifiers::SHIFT);
    assert_eq!(editor.selected_text(), "on");
    apply_key(&mut editor, Key::Char('a'), Modifiers::CTRL);
    assert_eq!(editor.selected_text(), "one two");
}

#[test]
fn insert_and_delete_are_the_clipboard_with_ctrl_and_shift_and_ctrl_delete_takes_a_word() {
    let mut editor = Editor::new("one two three");
    apply_key(&mut editor, Key::End, Modifiers::SHIFT);
    assert!(handles_key(Key::Insert, Modifiers::CTRL));
    assert!(!handles_key(Key::Insert, Modifiers::SHIFT), "paste arrives as text");
    let copied = apply_key(&mut editor, Key::Insert, Modifiers::CTRL);
    assert_eq!(
        (copied.copied.as_deref(), copied.changed),
        (Some("one two three"), false)
    );
    let looked = apply_read_only_input(&mut editor, EditorInput::Key(Key::Delete, Modifiers::SHIFT));
    assert_eq!(
        (looked.copied.as_deref(), looked.changed),
        (Some("one two three"), false)
    );
    let cut = apply_key(&mut editor, Key::Delete, Modifiers::SHIFT);
    assert_eq!((cut.copied.as_deref(), cut.changed), (Some("one two three"), true));
    let nothing = apply_key(&mut editor, Key::Delete, Modifiers::SHIFT);
    assert_eq!((nothing.copied, nothing.changed), (None, false));

    let mut editor = Editor::new("one two three");
    apply_key(&mut editor, Key::Delete, Modifiers::CTRL);
    assert_eq!(editor.text(), "two three");
}

#[test]
fn tab_is_taken_but_shift_tab_and_unknown_chords_are_declined() {
    assert!(handles_key(Key::Tab, Modifiers::NONE));
    assert!(!handles_key(Key::Tab, Modifiers::SHIFT));
    for key in [Key::Tab, Key::PageUp, Key::PageDown] {
        assert!(!handles_key(key, Modifiers::CTRL), "{key:?} with Ctrl switches tabs");
    }
    assert!(!handles_key(Key::Char('q'), Modifiers::CTRL));
    for key in [Key::Escape, Key::F(10), Key::ContextMenu, Key::Insert] {
        assert!(!handles_key(key, Modifiers::NONE), "{key:?}");
    }
}

#[test]
fn pointer_input_places_the_caret_and_extends_the_selection() {
    let mut editor = Editor::new("one\ntwo three");
    let at = |line, column| Position { line, column };
    let placed = apply_input(
        &mut editor,
        EditorInput::Pointer {
            position: at(1, 4),
            extend: false,
        },
    );
    assert!(!placed.changed);
    apply_input(
        &mut editor,
        EditorInput::Pointer {
            position: at(1, 99),
            extend: true,
        },
    );
    assert_eq!(
        editor.selected_text(),
        "three",
        "a column past the end is the end of the line"
    );
    apply_input(
        &mut editor,
        EditorInput::Pointer {
            position: at(99, 0),
            extend: false,
        },
    );
    assert!(apply_input(&mut editor, EditorInput::Text("!".to_owned())).changed);
    assert_eq!(editor.text(), "one\n!two three", "a line past the end is the last line");
}

#[test]
fn double_and_triple_clicks_select_the_word_and_the_line() {
    let mut editor = Editor::new("let value_1 = compute();\nnext");
    let at = |column| Position { line: 0, column };
    let mut word = |column| {
        apply_input(&mut editor, EditorInput::SelectWord(at(column)));
        editor.selected_text()
    };
    assert_eq!(word(6), "value_1");
    assert_eq!(word(4), "value_1", "the start of a word belongs to it");
    assert_eq!(
        (word(3), word(21)),
        ("let".to_owned(), "compute".to_owned()),
        "and its end"
    );
    assert_eq!(word(22), "();");
    assert_eq!(word(99), "();", "past the end is the last run of the line");
    apply_input(&mut editor, EditorInput::SelectLine(at(5)));
    assert_eq!(editor.selected_text(), "let value_1 = compute();\n");
    apply_input(&mut editor, EditorInput::SelectLine(Position { line: 1, column: 0 }));
    assert_eq!(editor.selected_text(), "next");
}

#[test]
fn a_long_press_takes_a_word_or_keeps_the_selection_it_is_on() {
    let mut editor = Editor::new("one  two");
    let mut selected = |column, on_text| {
        let position = Position { line: 0, column };
        apply_input(&mut editor, EditorInput::LongPress { position, on_text }).selected
    };
    assert_eq!(selected(1, true).as_deref(), Some("one"));
    assert_eq!(selected(4, true), None, "between two spaces is no word");
    assert_eq!(selected(8, false), None, "right of the end of the line");
    editor.select_all();
    let press = EditorInput::LongPress {
        position: Position { line: 0, column: 1 },
        on_text: true,
    };
    assert_eq!(
        apply_input(&mut editor, press.clone()).selected.as_deref(),
        Some("one  two")
    );
    assert_eq!(apply_input(&mut Editor::new(""), press).selected, None);
}

#[test]
fn the_return_value_says_whether_the_text_changed() {
    let mut editor = Editor::new("ab");
    assert!(!apply_key(&mut editor, Key::Right, Modifiers::NONE).changed);
    assert!(apply_key(&mut editor, Key::Char('c'), Modifiers::NONE).changed);
}

#[test]
fn ctrl_c_copies_the_selection_and_ctrl_x_also_removes_it_as_one_undo_step() {
    let mut editor = Editor::new("one two");
    assert_eq!(
        apply_key(&mut editor, Key::Char('c'), Modifiers::CTRL),
        EditorOutcome::default()
    );
    apply_key(
        &mut editor,
        Key::Right,
        Modifiers {
            shift: true,
            ctrl: true,
            ..Modifiers::NONE
        },
    );
    let copy = apply_key(&mut editor, Key::Char('c'), Modifiers::CTRL);
    assert_eq!((copy.changed, copy.copied.as_deref()), (false, Some("one ")));
    let cut = apply_key(&mut editor, Key::Char('x'), Modifiers::CTRL);
    assert_eq!((cut.changed, cut.copied.as_deref()), (true, Some("one ")));
    assert_eq!(editor.text(), "two");
    apply_key(&mut editor, Key::Char('z'), Modifiers::CTRL);
    assert_eq!(editor.text(), "one two");
    assert!(!handles_key(Key::Char('v'), Modifiers::CTRL), "paste arrives as text");
    assert!(handles_key(Key::Char('x'), Modifiers::CTRL));
}
