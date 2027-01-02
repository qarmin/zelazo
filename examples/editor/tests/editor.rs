use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

use serde_json::{Value, json};
use zelazo_app::{Key, Modifiers};
use zelazo_example_editor::{BIG_BATCH, EDITOR_KEY, Notes, SMALL_BATCH};
use zelazo_test::Harness;

fn harness() -> Harness<Notes> {
    Harness::new(Notes::default()).size(760, 520)
}

#[test]
fn the_buttons_make_big_documents_and_undo_takes_them_back() {
    let mut h = harness();
    h.click("add-100k").unwrap();
    h.click("add-1k").unwrap();
    assert_eq!(h.app().editor.buffer().len_lines(), BIG_BATCH + SMALL_BATCH + 1);
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    assert!(tree.nodes.len() < 200, "{} nodes", tree.nodes.len());
    h.click("undo").unwrap();
    assert_eq!(h.app().editor.buffer().len_lines(), BIG_BATCH + 1);
    h.click("redo").unwrap();
    assert_eq!(h.app().editor.buffer().len_lines(), BIG_BATCH + SMALL_BATCH + 1);
}

#[test]
fn lines_copied_to_the_clipboard_can_be_pasted_where_the_caret_is() {
    let mut h = harness();
    h.focus(EDITOR_KEY).unwrap();
    h.type_text(EDITOR_KEY, "start ").unwrap();
    h.click("copy-100k").unwrap();
    assert!(h.clipboard().is_some_and(|text| text.starts_with("00000001: ")));
    h.click("paste").unwrap();
    assert_eq!(h.settle(), 1, "the clipboard's text arrives as a message");
    assert!(h.app().editor.text().starts_with("start 00000001: "));
    assert_eq!(h.app().editor.buffer().len_lines(), BIG_BATCH + 1);
}

#[test]
fn ctrl_x_and_ctrl_v_move_text_through_the_clipboard_and_a_replay_pastes_the_same() {
    let mut h = harness();
    h.type_text(EDITOR_KEY, "alpha beta").unwrap();
    h.press_key(
        Key::Left,
        Modifiers {
            shift: true,
            ctrl: true,
            ..Modifiers::NONE
        },
    )
    .unwrap();
    h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap();
    assert_eq!(h.clipboard().as_deref(), Some("beta"));
    assert_eq!(h.app().editor.text(), "alpha ");
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    h.press_key(Key::Char('v'), Modifiers::CTRL).unwrap();
    h.press_key(Key::Insert, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().editor.text(), "betabetaalpha ");
    let replayed = zelazo_app::Runtime::replay(Notes::default(), h.runtime().log());
    assert_eq!(
        replayed.app().editor.text(),
        "betabetaalpha ",
        "the pasted text is in the log"
    );
}

#[test]
fn typing_in_a_hundred_thousand_line_document_builds_only_what_is_visible() {
    let mut h = harness();
    h.click("add-100k").unwrap();
    h.focus(EDITOR_KEY).unwrap();
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    for _ in 0..5 {
        h.press_key(Key::Char('x'), Modifiers::NONE).unwrap();
        let tree = h.tree().unwrap();
        assert!(tree.nodes.len() < 200, "{} nodes", tree.nodes.len());
    }
    assert!(h.app().editor.text().ends_with("xxxxx"));
}

#[test]
fn line_numbers_of_eight_digits_fit_beside_the_text() {
    let mut h = Harness::new(Notes::with_text(&"\n".repeat(10_000_050))).size(760, 520);
    h.focus(EDITOR_KEY).unwrap();
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    assert!(
        h.tree().unwrap().node("editor-no-10000050").is_some(),
        "the end of the text is in sight"
    );
    h.assert_clean();
}

#[test]
fn the_status_line_follows_the_caret() {
    let mut h = harness();
    h.focus(EDITOR_KEY).unwrap();
    h.type_text(EDITOR_KEY, "ab").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert!(h.app().status().contains("Ln 2, Col 1"), "{}", h.app().status());
}

#[test]
fn an_input_method_composes_on_the_caret_line_and_commits_into_the_buffer() {
    let mut h = harness();
    h.type_text(EDITOR_KEY, "ab").unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    let line = format!("{EDITOR_KEY}-line-0");
    let caret = format!("{EDITOR_KEY}-caret");
    let before = h.rect(caret.as_str()).unwrap().x;

    h.ime_preedit("にほ", None).unwrap();
    assert!(
        h.rect(caret.as_str()).unwrap().x > before,
        "the caret is after the composed text"
    );
    assert_eq!(h.text(&line).as_deref(), Some("aにほb"));
    assert_eq!(h.app().editor.text(), "ab", "the buffer has no composed text");
    let under = h.rect(format!("{EDITOR_KEY}-composition").as_str()).unwrap();
    assert_eq!(under.x.to_bits(), before.to_bits());
    let tree = h.tree().unwrap();
    // No bundled font has CJK yet (DECISIONS.md open decisions): the composed text shows boxes, and the harness says so.
    let codes: Vec<_> = tree.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["W-RENDER-004"], "{:?}", tree.diagnostics);

    h.ime_preedit("にほ", Some((3, 6))).unwrap();
    let active = h.rect(format!("{EDITOR_KEY}-composition-active").as_str()).unwrap();
    let under = h.rect(format!("{EDITOR_KEY}-composition").as_str()).unwrap();
    assert_eq!(
        (under.height, active.height),
        (1.0, 2.0),
        "the active segment is the thicker line"
    );
    assert!(active.x > under.x, "only the second character is active");

    h.ime_commit("日本").unwrap();
    assert_eq!(h.app().editor.text(), "a日本b");
    h.rect(format!("{EDITOR_KEY}-composition").as_str()).unwrap_err();
    assert_eq!(h.text(&line).as_deref(), Some("a日本b"));
}

#[test]
fn the_editor_binary_speaks_the_protocol_on_stdio() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_editor"))
        .arg("--stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn editor");
    let mut out = BufReader::new(child.stdout.take().expect("stdout"));
    let mut ask = |id: u32, method: &str, params: Value| -> Value {
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(child.stdin.as_mut().expect("stdin"), "{request}").expect("write");
        let mut line = String::new();
        out.read_line(&mut line).expect("read");
        serde_json::from_str(&line).expect("json")
    };
    ask(1, "input", json!({"action": "click", "target": {"key": "add-1k"}}));
    ask(2, "input", json!({"action": "focus", "target": {"key": "editor"}}));
    ask(
        3,
        "input",
        json!({"action": "type_text", "target": {"key": "editor"}, "text": "hello"}),
    );
    let tree = ask(4, "tree", json!({}));
    let texts: Vec<String> = tree
        .pointer("/result/nodes")
        .and_then(Value::as_array)
        .map_or_default(|nodes| {
            nodes
                .iter()
                .filter_map(|n| n.get("text").and_then(Value::as_str).map(str::to_owned))
                .collect()
        });
    assert!(texts.iter().any(|t| t.starts_with("hello00000001")), "{texts:?}");
    let shot = ask(5, "screenshot", json!({"target": {"key": "editor"}}));
    assert_eq!(shot.pointer("/result/mime"), Some(&json!("image/png")));
    drop(child.stdin.take());
    assert!(child.wait().expect("wait").success());
}

#[test]
fn ctrl_f_finds_as_it_is_typed_and_escape_gives_the_keyboard_back() {
    let mut h = Harness::new(Notes::with_text("one two\nTwo three\ntwofold")).size(760, 520);
    h.focus(EDITOR_KEY).unwrap();
    h.press_key(Key::Char('f'), Modifiers::CTRL).unwrap();
    for letter in ['t', 'w', 'o'] {
        h.key(Key::Char(letter)).unwrap();
    }
    assert_eq!(h.text("find-bar-text-suffix").as_deref(), Some("1 of 3"));
    h.key(Key::Enter).unwrap();
    assert_eq!(h.text("find-bar-text-suffix").as_deref(), Some("2 of 3"));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    h.press_key(Key::Enter, shift).unwrap();
    h.press_key(Key::Enter, shift).unwrap();
    assert_eq!(
        h.app().editor.selections().primary().range(),
        18..21,
        "round to the last"
    );
    h.click("find-bar-case").unwrap();
    assert_eq!(h.text("find-bar-text-suffix").as_deref(), Some("2 of 2"));
    h.click("find-bar-word").unwrap();
    assert_eq!(h.text("find-bar-text-suffix").as_deref(), Some("1 of 1"));
    h.assert_clean();
    h.key(Key::Escape).unwrap();
    h.rect("find-bar").unwrap_err();
    h.key(Key::Char('2')).unwrap();
    assert_eq!(
        h.app().editor.text(),
        "one 2\nTwo three\ntwofold",
        "typing replaces the match"
    );
}

#[test]
fn everything_is_replaced_from_the_bar_in_one_step() {
    let mut h = Harness::new(Notes::with_text("tab, Tab, tabs")).size(760, 520);
    h.focus(EDITOR_KEY).unwrap();
    h.press_key(Key::Char('h'), Modifiers::CTRL).unwrap();
    h.type_text("find-bar-text", "tab").unwrap();
    h.type_text("find-bar-replacement", "space").unwrap();
    h.click("find-bar-replace-all").unwrap();
    assert_eq!(h.app().editor.text(), "space, space, spaces");
    assert_eq!(h.text("find-bar-text-suffix").as_deref(), Some("No matches"));
    h.key(Key::Escape).unwrap();
    h.rect("find-bar")
        .expect_err("the button that lost its use keeps the keys to itself");
    h.click("undo").unwrap();
    assert_eq!(h.app().editor.text(), "tab, Tab, tabs");
    h.assert_clean();
}

#[test]
fn a_word_of_the_text_completes_the_one_being_typed() {
    let mut h = Harness::new(Notes::with_text("let shoulder = 1;\nlet short = ")).size(800, 500);
    h.click(EDITOR_KEY).unwrap();
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    h.type_text(EDITOR_KEY, "shou").unwrap();
    h.assert_clean();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().editor.text(), "let shoulder = 1;\nlet short = shoulder");
}

#[test]
fn ctrl_f_takes_the_focus_back_to_a_bar_that_is_open_already() {
    let mut h = harness();
    h.focus(EDITOR_KEY).unwrap();
    h.press_key(Key::Char('f'), Modifiers::CTRL).unwrap();
    h.key(Key::Char('a')).unwrap();
    h.focus(EDITOR_KEY).unwrap();
    h.press_key(Key::Char('f'), Modifiers::CTRL).unwrap();
    h.key(Key::Char('b')).unwrap();
    assert_eq!(
        h.app().find.query.text,
        "b",
        "typed over the old text, which is selected"
    );
}

#[test]
fn enter_in_the_field_of_the_new_text_replaces_one_match() {
    let mut h = Harness::new(Notes::with_text("two two two")).size(760, 520);
    h.focus(EDITOR_KEY).unwrap();
    h.press_key(Key::Char('h'), Modifiers::CTRL).unwrap();
    h.type_text("find-bar-text", "two").unwrap();
    h.type_text("find-bar-replacement", "2").unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().editor.text(), "2 two two");
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().editor.text(), "2 2 two");
    h.key(Key::Char('!')).unwrap();
    assert_eq!(h.app().find.replacement, "2!", "the focus stays in the field");
}

#[test]
fn closing_the_window_asks_before_the_text_is_lost() {
    let mut h = harness();
    assert!(h.runtime_mut().ask_to_close(), "there is nothing to lose");
    h.type_text(EDITOR_KEY, "alpha").unwrap();
    assert!(!h.runtime_mut().ask_to_close());
    assert!(h.tree().unwrap().diagnostics.is_empty());
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert!(!h.app().asks_to_discard);
    assert!(!h.runtime_mut().ask_to_close());
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert!(!h.app().asks_to_discard, "Enter on the focused Cancel keeps the text");
    assert!(!h.take_quit());
    assert!(!h.runtime_mut().ask_to_close());
    h.press_key(Key::Char('c'), Modifiers::ALT).unwrap();
    assert!(!h.app().asks_to_discard, "the letter of Cancel");
    assert!(!h.runtime_mut().ask_to_close());
    h.press_key(Key::Char('d'), Modifiers::ALT).unwrap();
    assert!(h.take_quit());
}

#[test]
fn with_the_menu_open_tab_goes_into_it_and_escape_closes_it_instead_of_reaching_the_text() {
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        let mut h = harness();
        h.type_text(EDITOR_KEY, "alpha").unwrap();
        h.context_click(EDITOR_KEY).unwrap();
        h.press_key(Key::Tab, modifiers).unwrap();
        assert_eq!(h.app().editor.text(), "alpha");
        let focus = h.runtime().ui().focus.clone().unwrap();
        assert!(focus.as_str().starts_with("text-menu-item-"), "{focus}");
        h.key(Key::Escape).unwrap();
        assert!(h.runtime().node().find(&"text-menu".into()).is_none());
        let focus = h.runtime().ui().focus.clone().unwrap();
        assert_eq!(focus.as_str(), EDITOR_KEY);
        h.context_click(EDITOR_KEY).unwrap();
        h.key(Key::Escape).unwrap();
        assert!(h.runtime().node().find(&"text-menu".into()).is_none());
    }
}

#[test]
fn the_search_bar_fits_a_narrow_window_with_its_buttons_under_the_fields() {
    for (width, scale) in [(760, 1.0), (440, 1.0), (360, 1.0), (260, 1.0), (360, 1.25)] {
        let mut h = Harness::new(Notes::default()).size(width, 700).scale(scale);
        h.type_text(EDITOR_KEY, "one two one").unwrap();
        h.press_key(Key::Char('h'), Modifiers::CTRL).unwrap();
        h.type_text("find-bar-text", "one").unwrap();
        h.assert_clean();
        let bar = h.rect("find-bar").unwrap();
        let (field, close) = (h.rect("find-bar-text").unwrap(), h.rect("find-bar-close").unwrap());
        assert!(
            close.x + close.width <= bar.x + bar.width,
            "{width}: {close:?} in {bar:?}"
        );
        assert!(field.width > 60.0, "{width}: {field:?}");
        assert_eq!(
            close.y > field.y + field.height,
            width < 500,
            "{width}: {close:?} beside {field:?}"
        );
    }
}

#[test]
fn a_low_window_scrolls_the_page_when_the_search_bar_takes_its_room() {
    let mut h = Harness::new(Notes::default()).size(514, 297);
    h.press_key(Key::Char('h'), Modifiers::CTRL).unwrap();
    h.type_text("find-bar-text", "one").unwrap();
    h.assert_clean();
    h.scroll("page", 0.0, 1000.0).unwrap();
    let status = h.rect("status").unwrap();
    assert!(status.y + status.height <= 297.0, "{status:?}");
}
