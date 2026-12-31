use super::*;

fn looking_for(text: &str) -> FindState {
    FindState {
        open: true,
        query: Query::new(text),
        ..FindState::default()
    }
}

fn selected(editor: &Editor) -> Range<usize> {
    editor.selections().primary().range()
}

#[test]
fn next_and_previous_go_round_the_matches_from_the_caret() {
    let mut editor = Editor::new("one two one two one");
    let mut find = looking_for("one");
    editor.set_selections(Selections::caret(5));
    assert_eq!(find.current(&editor), None);
    let went = |find: &mut FindState, editor: &mut Editor, input: FindInput| {
        find.apply(editor, input);
        (selected(editor), find.current(editor))
    };
    assert_eq!(went(&mut find, &mut editor, FindInput::Next), (8..11, Some(1)));
    assert_eq!(went(&mut find, &mut editor, FindInput::Next), (16..19, Some(2)));
    assert_eq!(went(&mut find, &mut editor, FindInput::Next), (0..3, Some(0)));
    assert_eq!(went(&mut find, &mut editor, FindInput::Previous), (16..19, Some(2)));
    assert_eq!(went(&mut find, &mut editor, FindInput::Previous), (8..11, Some(1)));
}

#[test]
fn typing_the_text_keeps_the_match_it_grows_in() {
    let mut editor = Editor::new("tone ton tone");
    let mut find = FindState::default();
    find.apply(&mut editor, FindInput::Open { replacing: false });
    for (typed, at) in [("t", 0..1), ("to", 0..2), ("ton ", 5..9), ("ton", 5..8)] {
        find.apply(&mut editor, FindInput::Text(typed.to_owned()));
        assert_eq!(selected(&editor), at, "{typed:?}");
    }
    let outcome = find.apply(&mut editor, FindInput::Text("missing".to_owned()));
    assert_eq!((outcome, selected(&editor)), (FindOutcome::default(), 5..8));
}

#[test]
fn opening_takes_the_selected_words_but_not_lines() {
    let mut editor = Editor::new("one two\nthree");
    let mut find = looking_for("old");
    find.apply(&mut editor, FindInput::Open { replacing: false });
    assert_eq!(find.query.text, "old", "nothing is selected");
    editor.set_selections(Selections::single(Selection::new(4, 7)));
    find.apply(&mut editor, FindInput::Open { replacing: true });
    assert_eq!((find.query.text.as_str(), find.replacing), ("two", true));
    editor.select_all();
    find.apply(&mut editor, FindInput::Open { replacing: false });
    assert_eq!((find.query.text.as_str(), find.replacing), ("two", false));
}

#[test]
fn replacing_goes_match_by_match_and_never_into_what_it_put_in() {
    let mut editor = Editor::new("a b a b a");
    let mut find = looking_for("a");
    find.replacement = "aa".to_owned();
    assert!(
        !find.apply(&mut editor, FindInput::Replace).changed,
        "no match was selected yet"
    );
    assert_eq!(selected(&editor), 0..1);
    assert!(find.apply(&mut editor, FindInput::Replace).changed);
    assert_eq!(editor.text(), "aa b a b a");
    assert_eq!(selected(&editor), 5..6);
    find.apply(&mut editor, FindInput::Next);
    assert_eq!(selected(&editor), 9..10);
    find.apply(&mut editor, FindInput::Replace);
    assert_eq!(editor.text(), "aa b a b aa");
}

#[test]
fn replacing_all_is_one_step_to_undo() {
    let mut editor = Editor::new("Tab tab\nTAB");
    let mut find = looking_for("tab");
    find.replacement = "space".to_owned();
    assert!(find.apply(&mut editor, FindInput::ReplaceAll).changed);
    assert_eq!(editor.text(), "space space\nspace");
    editor.undo();
    assert_eq!(editor.text(), "Tab tab\nTAB");
    find.query.match_case = true;
    find.apply(&mut editor, FindInput::ReplaceAll);
    assert_eq!(editor.text(), "Tab space\nTAB");
    assert!(!looking_for("none").apply(&mut editor, FindInput::ReplaceAll).changed);
}

#[test]
fn closing_says_so_once() {
    let mut editor = Editor::default();
    let mut find = looking_for("x");
    assert!(find.apply(&mut editor, FindInput::Close).closed);
    assert!(!find.apply(&mut editor, FindInput::Close).closed);
}

#[test]
fn the_shortcuts_are_the_usual_ones() {
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    assert_eq!(
        find_shortcut(Key::Char('f'), Modifiers::CTRL),
        Some(FindInput::Open { replacing: false })
    );
    assert_eq!(
        find_shortcut(Key::Char('h'), Modifiers::CTRL),
        Some(FindInput::Open { replacing: true })
    );
    assert_eq!(find_shortcut(Key::F(3), Modifiers::NONE), Some(FindInput::Next));
    assert_eq!(find_shortcut(Key::F(3), shift), Some(FindInput::Previous));
    assert_eq!(find_shortcut(Key::Char('f'), Modifiers::NONE), None);
}

#[test]
fn matches_past_the_listed_ones_are_gone_to_and_replaced_as_the_others() {
    let many = zelazo_text_core::MOST_FOUND + 2000;
    let mut editor = Editor::new(&"e.".repeat(many));
    let mut find = looking_for("e");
    assert_eq!(editor.find(&find.query).len(), zelazo_text_core::MOST_FOUND);
    let end = 2 * many;
    editor.set_selections(Selections::caret(end));
    let mut go = |editor: &mut Editor, input| {
        find.apply(editor, input);
        selected(editor)
    };
    assert_eq!(go(&mut editor, FindInput::Previous), end - 2..end - 1);
    assert_eq!(go(&mut editor, FindInput::Previous), end - 4..end - 3);
    assert_eq!(go(&mut editor, FindInput::Next), end - 2..end - 1);
    assert_eq!(go(&mut editor, FindInput::Next), 0..1);
    assert_eq!(go(&mut editor, FindInput::Previous), end - 2..end - 1);
    go(&mut editor, FindInput::Replacement("ab".to_owned()));
    assert_eq!(go(&mut editor, FindInput::Replace), 0..1);
    assert_eq!(editor.buffer().len_chars(), end + 1);
    go(&mut editor, FindInput::ReplaceAll);
    assert_eq!(editor.text(), "ab.".repeat(many));
    editor.undo();
    editor.undo();
    assert_eq!(editor.text(), "e.".repeat(many));
}
