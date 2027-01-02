//! Keys that act on whole lines of the code editor, found places and the colors of a syntax, through the harness.

use std::ops::Range;

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{NodeKey, Token};
use zelazo_test::Harness;
use zelazo_text_core::{Editor, Position, Query, Selection, Selections};
use zelazo_widgets::{EditorInput, Indent, apply_input, apply_read_only_input, button, code_editor};

#[derive(Default)]
struct Code {
    editor: Editor,
    find: Option<Query>,
    wrap: bool,
    tabs: bool,
    read_only: bool,
}

/// Colors every `let` of a line.
fn lets(_: usize, line: &str) -> Vec<(Range<usize>, Token)> {
    line.match_indices("let")
        .map(|(at, word)| (at..at + word.len(), Token::new("color.accent")))
        .collect()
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
        let mut editor = code_editor(cx, "ed", "Code", &self.editor)
            .height(180.0)
            .wrap(self.wrap)
            .indent(if self.tabs { Indent::Tab } else { Indent::Spaces })
            .read_only(self.read_only)
            .comment_mark("//")
            .colors(lets);
        if let Some(query) = &self.find {
            editor = editor.matches(self.editor.find(query));
        }
        Element::container("page")
            .child(editor.build(|input| input))
            .with_children(
                self.read_only
                    .then(|| button(cx, "next", "Next").on_press(EditorInput::DragDone { copies: false })),
            )
    }
}

fn open(text: &str, selection: Range<usize>, code: Code) -> Harness<Code> {
    let mut editor = Editor::new(text);
    editor.set_selections(Selections::single(Selection::new(selection.start, selection.end)));
    let mut h = Harness::new(Code { editor, ..code }).size(400, 240);
    h.focus("ed").unwrap_or_default();
    h
}

const ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::NONE
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};

#[test]
fn tab_and_shift_tab_move_selected_lines_and_only_then() {
    let mut h = open("a\n  b\nc", 0..5, Code::default());
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(h.app().editor.text(), "    a\n      b\nc");
    h.press_key(Key::Tab, SHIFT).unwrap();
    h.press_key(Key::Tab, SHIFT).unwrap();
    assert_eq!(h.app().editor.text(), "a\nb\nc");
    let mut h = open(
        "ab",
        0..1,
        Code {
            tabs: true,
            ..Code::default()
        },
    );
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(h.app().editor.text(), "\tb", "part of a line is typed over");
    h.press_key(Key::Tab, SHIFT).unwrap();
    assert_eq!(h.app().editor.text(), "\tb");
}

#[test]
fn alt_and_the_arrows_move_and_copy_a_line_also_where_lines_wrap() {
    for wrap in [false, true] {
        let mut h = open(
            "one\ntwo\nthree",
            5..5,
            Code {
                wrap,
                ..Code::default()
            },
        );
        h.press_key(Key::Up, ALT).unwrap();
        assert_eq!(h.app().editor.text(), "two\none\nthree");
        h.press_key(Key::Down, ALT).unwrap();
        h.press_key(Key::Down, ALT).unwrap();
        assert_eq!(h.app().editor.text(), "one\nthree\ntwo");
        h.press_key(Key::Up, Modifiers { shift: true, ..ALT }).unwrap();
        assert_eq!(h.app().editor.text(), "one\nthree\ntwo\ntwo");
        assert_eq!(
            h.app()
                .editor
                .buffer()
                .position(h.app().editor.selections().primary().head)
                .line,
            2
        );
    }
}

#[test]
fn a_comment_a_deleted_line_and_an_indent_come_by_their_keys() {
    let mut h = open("  let a;\n  let b;", 4..4, Code::default());
    h.press_key(Key::Char('/'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().editor.text(), "  // let a;\n  let b;");
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.press_key(Key::Char('x'), Modifiers::NONE).unwrap();
    assert_eq!(h.app().editor.text(), "  // let a;\n  x\n  let b;");
    let delete = Modifiers {
        shift: true,
        ..Modifiers::CTRL
    };
    h.press_key(Key::Char('k'), delete).unwrap();
    h.press_key(Key::Char('k'), delete).unwrap();
    assert_eq!(h.app().editor.text(), "  // let a;");
}

#[test]
fn a_letter_with_alt_types_nothing() {
    let mut h = open("a", 0..0, Code::default());
    h.press_key(Key::Char('f'), ALT).unwrap();
    assert_eq!(h.app().editor.text(), "a");
}

#[test]
fn a_read_only_text_keeps_its_lines() {
    let mut h = open(
        "a\nb",
        0..3,
        Code {
            read_only: true,
            ..Code::default()
        },
    );
    for (key, modifiers) in [
        (Key::Tab, Modifiers::NONE),
        (Key::Down, ALT),
        (Key::Char('/'), Modifiers::CTRL),
        (
            Key::Char('k'),
            Modifiers {
                shift: true,
                ..Modifiers::CTRL
            },
        ),
    ] {
        h.press_key(key, modifiers).unwrap();
        assert_eq!(h.app().editor.text(), "a\nb", "{key:?}");
    }
}

#[test]
fn found_places_are_marked_on_every_row_and_line_they_reach() {
    let find = Some(Query::new("two\nth"));
    let mut h = open(
        "one two\nthree two",
        0..0,
        Code {
            find,
            ..Code::default()
        },
    );
    let (first, second) = (h.rect("ed-match-0-0").unwrap(), h.rect("ed-match-1-0").unwrap());
    let line = h.rect("ed-line-1").unwrap();
    assert_eq!(second.x, line.x, "the second line from its start");
    assert!(first.x > line.x && first.width > second.width, "{first:?} {second:?}");
    let long = "word ".repeat(20);
    let find = Some(Query::new("word word word word word word word word word word word"));
    let mut h = open(
        &long,
        0..0,
        Code {
            find,
            wrap: true,
            ..Code::default()
        },
    );
    let rows = [h.rect("ed-match-0-0").unwrap(), h.rect("ed-match-0-0-1").unwrap()];
    assert!(rows[1].y > rows[0].y, "{rows:?}");
    assert_eq!(rows[1].x, rows[0].x);
    h.assert_clean();
}

fn spans(h: &Harness<Code>, key: &str) -> Vec<(usize, usize)> {
    let node = h.runtime().node().find(&NodeKey::new(key));
    let spans = node.map_or_default(|node| node.style.effects.text_spans.clone());
    spans
        .iter()
        .map(|span| (span.start as usize, span.end as usize))
        .collect()
}

#[test]
fn a_syntax_colors_its_words_behind_tabs_and_in_wrapped_rows() {
    let colored = |h: &Harness<Code>, key: &str| -> Vec<String> {
        let node = h.runtime().node().find(&NodeKey::new(key));
        let text = match node.map(|node| &node.kind) {
            Some(zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(text))) => text.clone(),
            _ => String::new(),
        };
        spans(h, key)
            .into_iter()
            .filter_map(|(start, end)| text.get(start..end).map(str::to_owned))
            .collect()
    };
    let h = open("\tlet ż = 1; let\nnone", 0..0, Code::default());
    assert_eq!(colored(&h, "ed-line-0"), ["let", "let"]);
    assert!(colored(&h, "ed-line-1").is_empty());
    let wrapped = format!("{}let b", "let a; ".repeat(9));
    let mut h = open(
        &wrapped,
        0..0,
        Code {
            wrap: true,
            ..Code::default()
        },
    );
    h.frame().unwrap();
    h.frame().unwrap();
    let rows = [colored(&h, "ed-line-0"), colored(&h, "ed-line-0-1")];
    assert!(
        rows.iter()
            .all(|row| !row.is_empty() && row.iter().all(|word| word == "let")),
        "{rows:?}"
    );
    let long = format!("{}let", "a".repeat(3000));
    let h = open(&long, 0..0, Code::default());
    assert!(
        colored(&h, "ed-line-0").is_empty(),
        "the word is out of the part that is built"
    );
}

#[test]
fn what_is_marked_and_colored_moves_with_the_composed_text_before_it() {
    for wrap in [false, true] {
        // The head of the selection, where the text is composed, is its start.
        let mut h = open(
            "a let\nlet",
            6..6,
            Code {
                find: Some(Query::new("let")),
                wrap,
                ..Code::default()
            },
        );
        h.send(EditorInput::Pointer {
            position: Position { line: 0, column: 2 },
            extend: true,
        });
        let marks = ["ed-match-0-0", "ed-sel-0-0", "ed-match-1-1"];
        let before = marks.map(|mark| h.rect(mark).unwrap());
        assert_eq!(spans(&h, "ed-line-0"), [(2, 5)]);
        h.ime_preedit("let ż", None).unwrap();
        let after = marks.map(|mark| h.rect(mark).unwrap());
        let by = h.rect("ed-composition").unwrap().width;
        assert!(by > 30.0, "{by}");
        for (before, after) in before.iter().zip(&after).take(2) {
            assert!((after.x - before.x - by).abs() < 0.01, "{before:?} {after:?} by {by}");
            assert_eq!(after.width, before.width);
        }
        assert_eq!(after[2], before[2], "another line");
        assert_eq!(
            spans(&h, "ed-line-0"),
            [(8, 11)],
            "the composed text is no word of the code yet"
        );
        h.ime_preedit("", None).unwrap();
        assert_eq!(marks.map(|mark| h.rect(mark).unwrap()), before);
        h.assert_clean();
    }
}

#[test]
fn tab_leads_out_of_a_read_only_text() {
    let read_only = || Code {
        read_only: true,
        ..Code::default()
    };
    for selection in [0..0, 0..3] {
        let mut h = open("a\nb", selection.clone(), read_only());
        let focused = |h: &Harness<Code>| h.runtime().ui().focus.as_ref().is_some_and(|key| key.as_str() == "ed");
        assert!(focused(&h));
        h.key(Key::Tab).unwrap();
        assert!(!focused(&h), "{selection:?}");
        assert!(matches!(
            h.key(Key::Escape),
            Ok(zelazo_test::KeyOutcome::Ignored) | Err(_)
        ));
    }
}

#[test]
fn escape_lets_go_of_selected_lines_so_that_tab_leads_out() {
    let mut h = open("a\nb", 0..3, Code::default());
    h.key(Key::Tab).unwrap();
    assert_eq!(h.app().editor.text(), "    a\n    b");
    h.key(Key::Escape).unwrap();
    assert_eq!(h.app().editor.selected_text(), "");
    h.key(Key::Tab).unwrap();
    assert_eq!(h.app().editor.text(), "    a\n    b", "the focus moves on instead");
    h.key(Key::Left).unwrap();
    h.key(Key::Tab).unwrap();
    assert_eq!(h.app().editor.text(), "    a\n        b", "typed into again");
    let outcome = h.key(Key::Escape).unwrap();
    assert!(
        matches!(outcome, zelazo_test::KeyOutcome::Ignored),
        "left to a dialog around it"
    );
}
