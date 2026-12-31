use zelazo_text_core::{Editor, Motion, Selection, Selections};

fn editor_with(text: &str, caret: usize) -> Editor {
    let mut editor = Editor::new(text);
    editor.set_selections(Selections::caret(caret));
    editor
}

#[test]
fn typing_replaces_the_selection_and_leaves_a_caret_after_it() {
    let mut editor = Editor::new("hello world");
    editor.set_selections(Selections::single(Selection::new(0, 5)));
    editor.insert("bye");
    assert_eq!(editor.text(), "bye world");
    assert_eq!(editor.selections().primary(), Selection::caret(3));
}

#[test]
fn every_caret_of_a_multi_selection_gets_the_text() {
    let mut editor = Editor::new("a b c");
    editor.set_selections(Selections::from_vec(vec![
        Selection::caret(1),
        Selection::caret(3),
        Selection::caret(5),
    ]));
    editor.insert("!");
    assert_eq!(editor.text(), "a! b! c!");
    let carets: Vec<usize> = editor.selections().iter().map(|s| s.head).collect();
    assert_eq!(carets, [2, 5, 8]);
}

#[test]
fn backspace_and_delete_remove_whole_graphemes() {
    let mut editor = editor_with("xe\u{301}y", 3);
    editor.backspace();
    assert_eq!(editor.text(), "xy");
    let mut editor = editor_with("xe\u{301}y", 1);
    editor.delete_forward();
    assert_eq!(editor.text(), "xy");
}

#[test]
fn backspace_at_the_start_and_delete_at_the_end_do_nothing() {
    let mut editor = editor_with("ab", 0);
    editor.backspace();
    let mut tail = editor_with("ab", 2);
    tail.delete_forward();
    assert_eq!((editor.text(), tail.text()), ("ab".to_owned(), "ab".to_owned()));
    assert!(!editor.history().can_undo() && !tail.history().can_undo());
}

#[test]
fn consecutive_typing_is_one_undo_step_and_a_caret_move_splits_it() {
    let mut editor = Editor::new("");
    for letter in ["a", "b", "c"] {
        editor.insert(letter);
    }
    assert_eq!(editor.history().undo_steps(), 1);
    editor.move_caret(Motion::Left, false);
    editor.insert("X");
    assert_eq!(editor.history().undo_steps(), 2);
    assert!(editor.undo());
    assert_eq!(editor.text(), "abc");
    assert_eq!(editor.selections().primary(), Selection::caret(2));
    assert!(editor.undo());
    assert_eq!(editor.text(), "");
}

#[test]
fn redo_replays_what_undo_took_back_and_a_new_edit_drops_it() {
    let mut editor = Editor::new("");
    editor.insert("one");
    editor.undo();
    assert!(editor.history().can_redo());
    assert!(editor.redo());
    assert_eq!(editor.text(), "one");
    editor.undo();
    editor.insert("two");
    assert!(!editor.history().can_redo());
    assert!(!editor.redo());
}

#[test]
fn undo_restores_a_selection_that_was_replaced() {
    let mut editor = Editor::new("hello");
    editor.set_selections(Selections::single(Selection::new(1, 4)));
    editor.insert("X");
    editor.undo();
    assert_eq!(editor.text(), "hello");
    assert_eq!(editor.selections().primary(), Selection::new(1, 4));
}

#[test]
fn a_line_break_is_its_own_undo_step() {
    let mut editor = Editor::new("");
    editor.insert("a");
    editor.insert("\n");
    editor.insert("b");
    assert_eq!(editor.history().undo_steps(), 3);
}

#[test]
fn moving_with_extend_grows_the_selection_and_without_it_collapses_to_a_side() {
    let mut editor = editor_with("abcdef", 2);
    editor.move_caret(Motion::Right, true);
    editor.move_caret(Motion::Right, true);
    assert_eq!(editor.selections().primary(), Selection::new(2, 4));
    assert_eq!(editor.selected_text(), "cd");
    editor.move_caret(Motion::Left, false);
    assert_eq!(editor.selections().primary(), Selection::caret(2));
}

#[test]
fn up_and_down_keep_the_column_over_a_short_line() {
    let mut editor = editor_with("abcdef\nab\nabcdef", 5);
    editor.move_caret(Motion::Down, false);
    editor.move_caret(Motion::Down, false);
    assert_eq!(editor.selections().primary(), Selection::caret(16 - 1));
}

#[test]
fn select_all_and_selected_text_with_several_selections() {
    let mut editor = Editor::new("one two three");
    editor.select_all();
    assert_eq!(editor.selected_text(), "one two three");
    editor.set_selections(Selections::from_vec(vec![Selection::new(0, 3), Selection::new(8, 13)]));
    assert_eq!(editor.selected_text(), "one\nthree");
}

#[test]
fn delete_word_back_removes_the_word_before_the_caret() {
    let mut editor = editor_with("foo bar", 7);
    editor.delete_word_back();
    assert_eq!(editor.text(), "foo ");
}

#[test]
fn preedit_is_not_in_the_buffer_until_it_is_committed() {
    let mut editor = editor_with("ab", 1);
    editor.set_preedit("ni", 2);
    assert_eq!(editor.text(), "ab");
    assert_eq!(editor.preedit().map(|p| p.cursor), Some(2));
    editor.commit_preedit("你");
    assert_eq!(editor.text(), "a你b");
    assert!(editor.preedit().is_none());
}

#[test]
fn typing_clears_a_pending_composition() {
    let mut editor = Editor::new("");
    editor.set_preedit("x", 1);
    editor.insert("y");
    assert!(editor.preedit().is_none());
}

#[test]
fn sample_lines_are_appended_as_one_undo_step_and_continue_the_numbering() {
    let mut editor = Editor::new("first");
    editor.append_sample_lines(3);
    assert_eq!(editor.buffer().len_lines(), 5);
    assert!(editor.text().starts_with("first\n00000002: "));
    editor.append_sample_lines(2);
    assert!(editor.buffer().line_text(4).starts_with("00000005: "));
    assert!(editor.undo());
    assert_eq!(editor.buffer().len_lines(), 5);
    assert!(editor.undo());
    assert_eq!(editor.text(), "first");
}

/// Random edits, then undo everything: the text must be the original, and redo everything: the final text.
#[test]
fn random_edit_sequences_undo_and_redo_exactly() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |bound: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % bound as u64) as usize
    };
    for _ in 0..20 {
        let original = "zażółć gęślą\njaźń 👨‍👩‍👧 end\n\nx";
        let mut editor = Editor::new(original);
        for _ in 0..60 {
            let length = editor.buffer().len_chars();
            let a = next(length + 1);
            let b = next(length + 1);
            editor.set_selections(Selections::single(Selection::new(a, b)));
            match next(6) {
                0 => editor.insert("ą"),
                1 => editor.insert("\n"),
                2 => editor.backspace(),
                3 => editor.delete_forward(),
                4 => editor.delete_word_back(),
                _ => editor.insert("long inserted text"),
            }
        }
        let finished = editor.text();
        while editor.undo() {}
        assert_eq!(editor.text(), original);
        while editor.redo() {}
        assert_eq!(editor.text(), finished);
    }
}

#[test]
fn a_huge_document_edits_quickly() {
    let mut editor = Editor::new("");
    editor.append_sample_lines(200_000);
    assert_eq!(editor.buffer().len_lines(), 200_001);
    editor.set_selections(Selections::caret(editor.buffer().line_start(100_000)));
    editor.insert("EDIT ");
    assert!(editor.buffer().line_text(100_000).starts_with("EDIT "));
    editor.move_caret(Motion::DocumentEnd, false);
    assert_eq!(editor.selections().primary().head, editor.buffer().len_chars());
}

#[test]
fn the_revision_counts_text_changes_only() {
    let mut editor = Editor::new("ab");
    assert_eq!(editor.revision(), 0);
    editor.move_caret(Motion::Right, false);
    assert_eq!(editor.revision(), 0);
    editor.insert("x");
    editor.backspace();
    assert_eq!(editor.revision(), 2);
    editor.undo();
    assert_eq!(editor.revision(), 3);
    editor.backspace();
    editor.append_sample_lines(1);
    assert_eq!(editor.revision(), 5);
}

#[test]
fn a_drag_after_a_double_click_selects_whole_words_and_keeps_the_clicked_one() {
    let at = |column| zelazo_text_core::Position { line: 0, column };
    let mut editor = Editor::new("one two three four");
    editor.select_word_at(at(5));
    editor.drag_caret(at(10));
    assert_eq!(editor.selected_text(), "two three");
    editor.drag_caret(at(1));
    assert_eq!(
        editor.selected_text(),
        "one two",
        "back past the clicked word: it stays selected"
    );
    assert_eq!(editor.selections().primary().head, 0);
    editor.drag_caret(at(5));
    assert_eq!(editor.selected_text(), "two");
    editor.place_caret(at(2), false);
    editor.drag_caret(at(6));
    assert_eq!(editor.selected_text(), "e tw", "a single click drags by chars again");
}

#[test]
fn a_word_is_selected_from_both_of_its_ends() {
    let word_at = |column| {
        let mut editor = Editor::new("one (two)   x\n  three");
        editor.select_word_at(zelazo_text_core::Position { line: 0, column });
        editor.selected_text()
    };
    assert_eq!(
        [word_at(3), word_at(4), word_at(5), word_at(8)],
        ["one", "(", "two", "two"]
    );
    assert_eq!([word_at(9), word_at(10), word_at(13)], [")", "   ", "x"]);
}

#[test]
fn a_drag_after_a_triple_click_selects_whole_lines() {
    let at = |line, column| zelazo_text_core::Position { line, column };
    let mut editor = Editor::new("a\nbb\nccc\ndd");
    editor.select_line_at(at(1, 1));
    editor.drag_caret(at(2, 1));
    assert_eq!(editor.selected_text(), "bb\nccc\n");
    editor.drag_caret(at(0, 0));
    assert_eq!(editor.selected_text(), "a\nbb\n");
}

#[test]
fn another_text_is_a_change_a_view_can_tell() {
    let mut editor = Editor::new("one");
    let first = editor.revision();
    editor.set_text("two");
    let second = editor.revision();
    editor.insert("x");
    let typed = editor.revision();
    editor.set_text("three");
    let mut seen = vec![first, second, typed, editor.revision()];
    seen.dedup();
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(seen.is_sorted());
}

#[test]
fn an_undo_stops_where_the_application_ended_the_step() {
    let mut editor = Editor::new("");
    editor.insert("a");
    editor.insert("b");
    editor.end_undo_step();
    editor.insert("c");
    assert_eq!(editor.text(), "abc");
    editor.undo();
    assert_eq!(editor.text(), "ab");
    editor.undo();
    assert_eq!(editor.text(), "");
}
