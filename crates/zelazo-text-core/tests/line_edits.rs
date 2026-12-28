//! Edits of whole lines. In the texts here `|` is a caret and `<`, `>` are the ends of a selection.

use zelazo_text_core::{Editor, Selection, Selections};

fn editor(marked: &str) -> Editor {
    let (mut text, mut selections, mut start) = (String::new(), Vec::new(), 0);
    let mut at = 0;
    for char in marked.chars() {
        match char {
            '|' => selections.push(Selection::caret(at)),
            '<' => start = at,
            '>' => selections.push(Selection::new(start, at)),
            _ => {
                text.push(char);
                at += 1;
            }
        }
    }
    let mut editor = Editor::new(&text);
    editor.set_selections(Selections::from_vec(selections));
    editor
}

fn marked(editor: &Editor) -> String {
    let mut chars: Vec<String> = editor.text().chars().map(String::from).chain([String::new()]).collect();
    let mut mark = |at: usize, mark: char| {
        if let Some(char) = chars.get_mut(at) {
            char.insert(0, mark);
        }
    };
    for selection in editor.selections().iter() {
        if selection.is_caret() {
            mark(selection.head, '|');
        } else {
            mark(selection.start(), '<');
            // Before what stands there already: the end of one selection comes before the start of the next.
            mark(selection.end(), '>');
        }
    }
    chars.concat()
}

fn after(before: &str, edit: impl Fn(&mut Editor)) -> String {
    let mut editor = editor(before);
    let text = editor.text();
    edit(&mut editor);
    let result = marked(&editor);
    if editor.text() != text {
        editor.undo();
        assert_eq!(marked(&editor), before, "one step undoes it, with the selections");
        editor.redo();
        assert_eq!(marked(&editor), result);
    }
    result
}

#[test]
fn indenting_goes_before_every_selected_line_that_has_text() {
    let indent = |text: &str| after(text, |editor| editor.indent_lines("  "));
    assert_eq!(indent("a\n<b\n\nc>\nd"), "a\n<  b\n\n  c>\nd");
    assert_eq!(
        indent("<a\n>b"),
        "<  a\n>b",
        "a line whose break ends the selection is the last one"
    );
    assert_eq!(indent("|a\nb"), "  |a\nb");
}

#[test]
fn unindenting_takes_a_tab_or_what_spaces_there_are() {
    let unindent = |text: &str| after(text, |editor| editor.unindent_lines(4));
    assert_eq!(
        unindent("<\tone\n      two\n  three\nfour>"),
        "<one\n  two\nthree\nfour>"
    );
    assert_eq!(unindent("  |  x"), "|x", "a caret in what goes stays at its start");
    assert_eq!(unindent("x|"), "x|");
}

#[test]
fn a_comment_mark_goes_before_the_lines_at_one_column_and_away_again() {
    let toggle = |text: &str| after(text, |editor| editor.toggle_comment("//"));
    assert_eq!(toggle("  <if a {\n\n      b>\n"), "  <// if a {\n\n  //     b>\n");
    assert_eq!(toggle("  <// if a {\n\n  //     b>\n"), "  <if a {\n\n      b>\n");
    assert_eq!(
        toggle("<//a\n  b>"),
        "<// //a\n//   b>",
        "one line without a mark: all get one"
    );
    assert_eq!(toggle("//a|"), "a|");
}

#[test]
fn lines_trade_places_with_the_one_above_or_below() {
    let up = |text: &str| after(text, |editor| editor.move_lines(true));
    let down = |text: &str| after(text, |editor| editor.move_lines(false));
    assert_eq!(up("one\nt|wo\nthree"), "t|wo\none\nthree");
    assert_eq!(
        up("one\ntwo\nthr|ee"),
        "one\nthr|ee\ntwo",
        "the last line has no break to bring"
    );
    assert_eq!(down("o<ne\nt>wo\nthree"), "three\no<ne\nt>wo");
    assert_eq!(down("<one\n>two\nthree"), "two\n<one>\nthree");
    assert_eq!(up("on|e\ntwo"), "on|e\ntwo");
    assert_eq!(down("one\ntw|o"), "one\ntw|o");
    assert_eq!(up("a\nb|\nc\nd|"), "b|\na\nd|\nc", "each caret moves its own line");
}

#[test]
fn a_copy_of_the_lines_comes_under_or_over_them() {
    let under = |text: &str| after(text, |editor| editor.duplicate_lines(false));
    let over = |text: &str| after(text, |editor| editor.duplicate_lines(true));
    assert_eq!(under("o|ne\ntwo"), "one\no|ne\ntwo");
    assert_eq!(over("one\nt|wo"), "one\nt|wo\ntwo");
    assert_eq!(under("a<b\nc>d"), "ab\ncd\na<b\nc>d");
    assert_eq!(under("a|\nb\nc|"), "a\na|\nb\nc\nc|");
}

#[test]
fn deleted_lines_take_a_break_with_them() {
    let delete = |text: &str| after(text, Editor::delete_lines);
    assert_eq!(delete("one\nt|wo\nthree"), "one\n|three");
    assert_eq!(delete("one\ntw|o"), "one|");
    assert_eq!(delete("on|ly"), "|");
    assert_eq!(delete("a\n<b\nc>\nd"), "a\n|d");
}

#[test]
fn a_line_break_keeps_the_indent_the_caret_is_behind() {
    let enter = |text: &str| after(text, Editor::insert_line_break);
    assert_eq!(enter("  one|"), "  one\n  |");
    assert_eq!(enter("\t one| two"), "\t one\n\t | two");
    assert_eq!(enter(" |  x"), " \n |  x", "only what is before the caret");
    assert_eq!(enter("  a<b\nc>d"), "  a\n  |d");
    assert_eq!(enter("a|\n  b|"), "a\n|\n  b\n  |");
}

#[test]
fn a_selection_over_a_break_means_lines() {
    assert!(editor("a<b\nc>").selects_lines());
    assert!(!editor("a<b>\nc").selects_lines());
    assert!(!editor("a|b\nc").selects_lines());
}

#[test]
fn lines_that_end_with_two_chars_keep_them_and_the_selection() {
    let up = |text: &str| after(text, |editor| editor.move_lines(true));
    let down = |text: &str| after(text, |editor| editor.move_lines(false));
    assert_eq!(down("<one\r\n>two\r\nthree"), "two\r\n<one>\r\nthree");
    assert_eq!(up("one\r\n<two\r\n>three"), "<two>\r\none\r\nthree");
    assert_eq!(up("one\r\ntwo\r\nthr|ee"), "one\r\nthr|ee\r\ntwo");
    let under = |text: &str| after(text, |editor| editor.duplicate_lines(false));
    let over = |text: &str| after(text, |editor| editor.duplicate_lines(true));
    assert_eq!(under("o|ne\r\ntwo"), "one\r\no|ne\r\ntwo");
    assert_eq!(
        over("one\r\nt|wo"),
        "one\r\nt|wo\r\ntwo",
        "the last line as the one above it"
    );
    assert_eq!(under("a|\r\nb\r\nc|"), "a\r\na|\r\nb\r\nc\r\nc|");
    assert_eq!(under("on|e"), "one\non|e");
    let enter = |text: &str| after(text, Editor::insert_line_break);
    assert_eq!(enter("  one|\r\ntwo"), "  one\r\n  |\r\ntwo");
    assert_eq!(enter("one\r\ntwo|"), "one\r\ntwo\r\n|");
    assert_eq!(enter("a|\r\n  b|"), "a\r\n|\r\n  b\r\n  |");
    let delete = |text: &str| after(text, Editor::delete_lines);
    assert_eq!(delete("one\r\nt|wo\r\nthree"), "one\r\n|three");
}
