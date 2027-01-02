use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Node, Size, Style, Token};
use zelazo_layout::layout_window;
use zelazo_test::{Harness, TreeDump};
use zelazo_text::{SharedText, TextMeasure};
use zelazo_text_core::{Editor, Selection, Selections};
use zelazo_theme::Theme;
use zelazo_widgets::{CODE_CHAR_WIDTH, CODE_ROW_HEIGHT, EditorInput, apply_input, code_editor, column};

mod wrapped;

struct Notes {
    editor: Editor,
    reveal: u64,
    wrap: bool,
}

impl App for Notes {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input);
        self.reveal += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        let editor = code_editor(cx, "ed", "Notes", &self.editor)
            .height(180.0)
            .reveal_caret(self.reveal)
            .wrap(self.wrap)
            .build(|input| input);
        column(cx, "page", Space::Md, [editor])
    }
}

fn harness(text: &str) -> Harness<Notes> {
    selected(text, Selection::caret(0))
}

fn selected(text: &str, selection: Selection) -> Harness<Notes> {
    notes(text, selection, false)
}

fn wrapped(text: &str) -> Harness<Notes> {
    notes(text, Selection::caret(0), true)
}

fn notes(text: &str, selection: Selection, wrap: bool) -> Harness<Notes> {
    let mut editor = Editor::new(text);
    editor.set_selections(Selections::single(selection));
    Harness::new(Notes {
        editor,
        reveal: 0,
        wrap,
    })
    .size(480, 240)
}

fn rect_of(tree: &TreeDump, key: &str) -> Option<(f32, f32, f32, f32)> {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .map(|n| (n.rect.x, n.rect.y, n.rect.width, n.rect.height))
}

#[test]
fn the_mono_advance_the_widget_assumes_is_what_the_font_really_has() {
    let theme = Theme::dark();
    let mut text = Node::text("probe", "0000000000");
    text.style = Style {
        typography: Some(Token::new("type.mono")),
        ..Style::default()
    };
    let measure = TextMeasure::new(SharedText::new(), theme);
    let layout = layout_window(
        &Node::container("root").child(text),
        Size {
            width: 400.0,
            height: 100.0,
        },
        &measure,
    );
    let probe = layout.get(&"probe".into()).expect("probe");
    assert!(
        (probe.rect.width - 10.0 * CODE_CHAR_WIDTH).abs() <= 1.0,
        "{}",
        probe.rect.width
    );
}

#[test]
fn typing_shows_the_text_and_moves_the_caret_one_column_per_character() {
    let mut h = harness("");
    h.focus("ed").unwrap();
    h.type_text("ed", "ab").unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    assert_eq!(h.app().editor.text(), "ab");
    let (line_x, ..) = rect_of(&tree, "ed-line-0").unwrap();
    let (caret_x, _, caret_w, caret_h) = rect_of(&tree, "ed-caret").unwrap();
    assert!(
        (caret_x - (line_x + 2.0 * CODE_CHAR_WIDTH)).abs() <= 1.0,
        "layout snaps to whole pixels"
    );
    assert_eq!((caret_w, caret_h), (2.0, CODE_ROW_HEIGHT));
}

#[test]
fn keys_edit_move_and_select_through_the_message_path() {
    let mut h = harness("one\ntwo");
    h.focus("ed").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::End, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().editor.selected_text(), "two");
    let tree = h.tree().unwrap();
    assert!(
        rect_of(&tree, "ed-sel-1-0").is_some(),
        "the selection is drawn on line 1"
    );
    assert!(rect_of(&tree, "ed-sel-0-0").is_none());
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    assert_eq!(h.app().editor.text(), "one\n");
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().editor.text(), "one\ntwo");
}

#[test]
fn a_selection_across_lines_is_drawn_on_each_of_them() {
    let mut h = selected("abc\ndef\nghi", Selection::new(1, 9));
    let tree = h.tree().unwrap();
    let widths: Vec<f32> = (0..3)
        .filter_map(|line| rect_of(&tree, &format!("ed-sel-{line}-0")).map(|r| r.2))
        .collect();
    let expected = [3.0 * CODE_CHAR_WIDTH, 4.0 * CODE_CHAR_WIDTH, CODE_CHAR_WIDTH];
    assert_eq!(widths.len(), 3);
    assert!(
        widths.iter().zip(expected).all(|(got, want)| (got - want).abs() <= 1.0),
        "{widths:?}"
    );
}

#[test]
fn a_huge_document_builds_only_the_visible_lines_and_the_caret_stays_in_view() {
    let mut editor = Editor::new("");
    editor.append_sample_lines(300_000);
    let mut h = Harness::new(Notes {
        editor,
        reveal: 0,
        wrap: false,
    })
    .size(480, 240);
    assert!(h.tree().unwrap().nodes.len() < 120);
    h.focus("ed").unwrap();
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let (_, caret_y, ..) = rect_of(&tree, "ed-caret").expect("the caret line is built after jumping to the end");
    let (_, editor_y, _, editor_h) = rect_of(&tree, "ed").unwrap();
    assert!(
        caret_y >= editor_y && caret_y + CODE_ROW_HEIGHT <= editor_y + editor_h + 0.01,
        "{caret_y} in {editor_y}+{editor_h}"
    );
    assert!(tree.nodes.len() < 120);
}

/// The window point in the middle of a column boundary's row: where a click lands to put the caret there.
fn point_at(h: &mut Harness<Notes>, line: usize, column: usize) -> (f32, f32) {
    let tree = h.tree().expect("a tree");
    let (editor_x, editor_y, ..) = rect_of(&tree, "ed").expect("the editor is laid out");
    let text_left = 64.0;
    (
        editor_x + text_left + column as f32 * CODE_CHAR_WIDTH,
        editor_y + (line as f32 + 0.5) * CODE_ROW_HEIGHT,
    )
}

fn caret(h: &Harness<Notes>) -> (usize, usize) {
    let editor = &h.app().editor;
    let position = editor.buffer().position(editor.selections().primary().head);
    (position.line, position.column)
}

#[test]
fn a_click_in_the_text_focuses_the_editor_and_puts_the_caret_there() {
    let mut h = harness("first line\nsecond line\nthird");
    let point = point_at(&mut h, 1, 3);
    h.click(point).unwrap();
    assert_eq!(caret(&h), (1, 3));
    assert_eq!(
        h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("ed")
    );
    h.type_text("ed", "X").unwrap();
    assert_eq!(h.app().editor.text(), "first line\nsecXond line\nthird");
    let past_the_end = point_at(&mut h, 2, 40);
    h.click(past_the_end).unwrap();
    assert_eq!(caret(&h), (2, 5), "a click right of a line is the end of that line");
    h.assert_clean();
}

#[test]
fn shift_click_and_dragging_select_from_the_anchor() {
    let mut h = harness("first line\nsecond line\nthird");
    let (start, end) = (point_at(&mut h, 0, 6), point_at(&mut h, 1, 6));
    h.click(start).unwrap();
    h.click_with(end, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().editor.selected_text(), "line\nsecond");
    let (from, to) = (point_at(&mut h, 1, 7), point_at(&mut h, 2, 2));
    h.drag(from, to).unwrap();
    assert_eq!(h.app().editor.selected_text(), "line\nth");
    h.click(start).unwrap();
    h.drag(to, from).unwrap();
    assert_eq!(
        h.app().editor.selected_text(),
        "line\nth",
        "dragging backwards selects the same text"
    );
    assert_eq!(caret(&h), (1, 7));
    h.assert_clean();
}

#[test]
fn a_long_line_scrolls_sideways_to_keep_the_caret_in_view_under_a_fixed_gutter() {
    let long = "x".repeat(300);
    let mut h = harness(&format!("short\n{long}"));
    h.focus("ed").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let (editor_x, _, editor_w, _) = rect_of(&tree, "ed").unwrap();
    let (caret_x, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert!(
        caret_x > editor_x + 64.0 && caret_x + 2.0 <= editor_x + editor_w,
        "caret at {caret_x}, editor {editor_x}+{editor_w}"
    );
    let (gutter_x, ..) = rect_of(&tree, "ed-gutter-1").unwrap();
    assert!(
        (gutter_x - editor_x).abs() <= 2.0,
        "the gutter does not scroll: {gutter_x}"
    );
    let scrolled = h.runtime().ui().scroll[&"ed".into()].x;
    assert!(scrolled > 1000.0, "{scrolled}");
    // A fractional offset would put every box and glyph between pixels and stop the repaint from moving pixels.
    for typed in ["", "y", "yy"] {
        h.type_text("ed", typed).unwrap();
        let tree = h.tree().unwrap();
        let scrolled = h.runtime().ui().scroll[&"ed".into()].x;
        let (gutter_x, ..) = rect_of(&tree, "ed-gutter-1").unwrap();
        assert_eq!(
            (scrolled.fract(), gutter_x.fract()),
            (0.0, 0.0),
            "{scrolled} {gutter_x}"
        );
    }
    let click = point_at(&mut h, 1, 3);
    h.click(click).unwrap();
    assert_eq!(caret(&h).0, 1);
    assert!(
        caret(&h).1 > 200,
        "a click counts the scrolled columns: {:?}",
        caret(&h)
    );
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    h.tree().unwrap();
    assert_eq!(h.runtime().ui().scroll[&"ed".into()].x, 0.0, "Home scrolls back");
}

#[test]
fn the_caret_and_clicks_follow_the_shaped_text_not_a_column_count() {
    let mut h = harness("e\u{301}e\u{301}xy");
    h.focus("ed").unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    let tree = h.tree().unwrap();
    let (line_x, ..) = rect_of(&tree, "ed-line-0").unwrap();
    let (caret_x, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert!(
        (caret_x - (line_x + 4.0 * CODE_CHAR_WIDTH)).abs() <= 1.0,
        "six chars are four columns wide: caret {caret_x}, line {line_x}"
    );
    let third_cell = point_at(&mut h, 0, 3);
    h.click(third_cell).unwrap();
    assert_eq!(caret(&h), (0, 5), "the boundary after the fourth char's cluster and x");
    h.assert_clean();
}

#[test]
fn a_double_click_selects_the_word_and_a_triple_click_the_line() {
    let mut h = harness("first line\nsecond line\nthird");
    let point = point_at(&mut h, 1, 2);
    h.double_click(point).unwrap();
    assert_eq!(h.app().editor.selected_text(), "second");
    h.click_times(point, 3).unwrap();
    assert_eq!(h.app().editor.selected_text(), "second line\n");
    h.assert_clean();
}

#[test]
fn a_tab_is_as_wide_as_the_way_to_the_next_tab_stop() {
    let mut h = harness("a\tb");
    h.focus("ed").unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    let tree = h.tree().unwrap();
    let (line_x, ..) = rect_of(&tree, "ed-line-0").unwrap();
    let (caret_x, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert!(
        (caret_x - (line_x + 5.0 * CODE_CHAR_WIDTH)).abs() <= 1.0,
        "{caret_x} from {line_x}"
    );
    let inside_the_tab = point_at(&mut h, 0, 3);
    h.click(inside_the_tab).unwrap();
    assert_eq!(caret(&h), (0, 2), "the nearer side of the tab");
    h.assert_clean();
}

#[test]
fn ten_million_lines_down_the_caret_line_sits_on_whole_rows_of_the_right_height() {
    let lines = 10_000_000;
    let last = lines - 1;
    let mut h = selected(&"\n".repeat(last), Selection::caret(last - 3));
    h.focus("ed").unwrap();
    for _ in 0..3 {
        h.press_key(Key::Down, Modifiers::NONE).unwrap();
    }
    let tree = h.tree().unwrap();
    let rows: Vec<(usize, f32, f32)> = tree
        .nodes
        .iter()
        .filter_map(|n| {
            Some((
                n.key.as_str().strip_prefix("ed-row-")?.parse().ok()?,
                n.rect.y,
                n.rect.height,
            ))
        })
        .collect();
    assert!(rows.iter().any(|row| row.0 == last), "{rows:?}");
    assert!(
        rows.iter().all(|row| row.2.to_bits() == CODE_ROW_HEIGHT.to_bits()),
        "{rows:?}"
    );
    assert!(
        rows.windows(2)
            .all(|pair| (pair[1].1 - pair[0].1).to_bits() == CODE_ROW_HEIGHT.to_bits()),
        "{rows:?}"
    );
    let (_, caret_y, _, caret_height) = rect_of(&tree, "ed-caret").unwrap();
    let last_row = rows.iter().find(|row| row.0 == last).unwrap();
    assert_eq!((caret_y, caret_height), (last_row.1, CODE_ROW_HEIGHT));
}

#[test]
fn the_wheel_away_from_the_caret_shows_lines_where_it_scrolled() {
    let mut h = harness(&"line\n".repeat(5_000));
    h.focus("ed").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    let editor = h.rect("ed").unwrap();
    h.scroll_at(editor.x + 40.0, editor.y + 40.0, 0.0, 9_000.0).unwrap();
    let tree = h.tree().unwrap();
    let shown = tree
        .nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("ed-row-"))
        .filter(|n| n.rect.y >= editor.y - CODE_ROW_HEIGHT && n.rect.y < editor.bottom())
        .count();
    assert!(shown >= 8, "lines on screen after the wheel: {shown}");
}

#[test]
fn a_very_long_line_is_built_only_around_the_view_and_a_click_lands_where_the_caret_is_drawn() {
    let long: String = (0..200_000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
    let mut h = harness(&format!("short\n\t{long}"));
    h.focus("ed").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    for _ in 0..10 {
        h.press_key(Key::Left, Modifiers::NONE).unwrap();
    }
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let built = tree
        .nodes
        .iter()
        .find(|n| n.key.as_str() == "ed-line-1")
        .and_then(|n| n.text.as_deref())
        .expect("the long line is built");
    assert!(built.len() < 2_000, "only the columns around the view: {}", built.len());
    let (editor_x, editor_y, editor_w, _) = rect_of(&tree, "ed").unwrap();
    let (caret_x, caret_y, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert!(
        caret_x > editor_x + 64.0 && caret_x + 2.0 <= editor_x + editor_w,
        "caret at {caret_x}, editor {editor_x}+{editor_w}"
    );
    assert_eq!(caret(&h), (1, 200_001 - 10));
    h.click((caret_x + 1.0, caret_y + CODE_ROW_HEIGHT / 2.0)).unwrap();
    assert_eq!(caret(&h), (1, 200_001 - 10), "editor at {editor_y}");
    h.type_text("ed", "Z").unwrap();
    let tree = h.tree().unwrap();
    let (after, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert_eq!(caret(&h), (1, 200_001 - 9));
    assert!(
        after > editor_x + 64.0 && after + 2.0 <= editor_x + editor_w,
        "the caret stays in view after typing: {after}"
    );
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    h.tree().unwrap();
    assert_eq!(h.runtime().ui().scroll[&"ed".into()].x, 0.0, "Home scrolls back");
}

#[test]
fn the_caret_shows_only_while_the_editor_has_the_focus() {
    let mut h = harness("one\ntwo");
    let fill = |h: &mut Harness<Notes>| {
        let caret = h.node_json("ed-caret").unwrap();
        caret.pointer("/style/fill").is_some_and(|fill| !fill.is_null())
    };
    assert!(!fill(&mut h));
    h.focus("ed").unwrap();
    assert!(fill(&mut h));
    h.assert_clean();
}

#[test]
fn a_triple_click_on_an_empty_line_selects_only_that_line() {
    let mut h = harness("first\n\nthird\n");
    for (line, start, end) in [(1, 6, 7), (3, 13, 13)] {
        let point = point_at(&mut h, line, 0);
        h.click_times(point, 3).unwrap();
        let selection = h.app().editor.selections().primary();
        assert_eq!((selection.start(), selection.end()), (start, end), "line {line}");
    }
    h.assert_clean();
}

#[test]
fn a_caret_that_only_moves_is_no_step_to_undo() {
    let mut h = harness("");
    h.focus("ed").unwrap();
    for key in [
        Key::Char('a'),
        Key::Char('b'),
        Key::Left,
        Key::Right,
        Key::Left,
        Key::Char('c'),
    ] {
        h.key(key).unwrap();
    }
    assert_eq!(h.app().editor.text(), "acb");
    for key in [Key::Home, Key::End, Key::Left] {
        h.key(key).unwrap();
    }
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().editor.text(), "ab");
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().editor.text(), "");
}

#[test]
fn selecting_all_moves_nothing_out_of_sight() {
    let lines: Vec<String> = (0..100).map(|line| format!("line {line}")).collect();
    let mut h = harness(&lines.join("\n"));
    h.focus("ed").unwrap();
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.rect("ed-line-0").unwrap();
    h.key(Key::Right).unwrap();
    assert!(h.rect("ed-line-0").is_err(), "the next key shows the caret");
    h.rect("ed-line-99").unwrap();
}
