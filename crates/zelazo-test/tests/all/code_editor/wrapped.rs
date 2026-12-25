use zelazo_app::{Key, Modifiers};
use zelazo_test::{Harness, TreeDump};
use zelazo_text_core::Editor;
use zelazo_widgets::{CODE_CHAR_WIDTH, CODE_ROW_HEIGHT};

use super::*;

fn text_of<'a>(tree: &'a TreeDump, key: &str) -> Option<&'a str> {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .and_then(|n| n.text.as_deref())
}

#[test]
fn a_wrapped_line_breaks_into_rows_inside_the_editor_and_the_next_line_starts_below_them() {
    let mut h = wrapped(&format!("{}\nnext", "word ".repeat(40)));
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let (editor_x, _, editor_w, _) = rect_of(&tree, "ed").unwrap();
    let rows: Vec<_> = (0..)
        .map(|row| match row {
            0 => "ed-line-0".to_owned(),
            _ => format!("ed-line-0-{row}"),
        })
        .map_while(|key| rect_of(&tree, &key).map(|rect| (key, rect)))
        .collect();
    assert!(rows.len() > 2, "{rows:?}");
    let (_, (_, first_y, ..)) = rows[0];
    for (index, (key, (x, y, w, _))) in rows.iter().enumerate() {
        assert_eq!(*y, first_y + index as f32 * CODE_ROW_HEIGHT, "{key}");
        let text = text_of(&tree, key).unwrap();
        assert!(text.starts_with("word"), "a row starts at a word: {text:?}");
        let ink = x + text.trim_end().chars().count() as f32 * CODE_CHAR_WIDTH;
        assert!(
            ink <= editor_x + editor_w,
            "{key} ends at {ink} past {}",
            editor_x + editor_w
        );
        assert!(*w > 0.0, "{key}");
    }
    let (_, next_y, ..) = rect_of(&tree, "ed-line-1").unwrap();
    assert_eq!(next_y, first_y + rows.len() as f32 * CODE_ROW_HEIGHT);
    let (_, gutter_y, ..) = rect_of(&tree, "ed-gutter-1").unwrap();
    assert_eq!(gutter_y, next_y, "the line number stands at the first row of its line");
}

#[test]
fn the_caret_and_clicks_find_their_row_in_a_wrapped_line() {
    let mut h = wrapped(&format!("{}\nnext", "word ".repeat(40)));
    h.focus("ed").unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    let tree = h.tree().unwrap();
    assert_eq!(
        h.runtime().ui().scroll.get(&"ed".into()).map_or(0.0, |s| s.x),
        0.0,
        "no sideways scrolling"
    );
    let (_, line_y, ..) = rect_of(&tree, "ed-line-0").unwrap();
    let (_, next_y, ..) = rect_of(&tree, "ed-line-1").unwrap();
    let (_, caret_y, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert_eq!(
        caret_y,
        next_y - CODE_ROW_HEIGHT,
        "End stands on the last row of the line: {line_y}"
    );
    let first_row = text_of(&tree, "ed-line-0").unwrap().chars().count();
    let (row_x, row_y, ..) = rect_of(&tree, "ed-line-0-1").unwrap();
    h.click((row_x + 2.0 * CODE_CHAR_WIDTH, row_y + CODE_ROW_HEIGHT / 2.0))
        .unwrap();
    assert_eq!(caret(&h), (0, first_row + 2));
    h.click((row_x - 30.0, row_y + CODE_ROW_HEIGHT / 2.0)).unwrap();
    assert_eq!(caret(&h), (0, first_row), "left of a row is its start");
    let tree = h.tree().unwrap();
    let (caret_x, caret_y, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert_eq!(
        (caret_x, caret_y),
        (row_x, row_y),
        "a caret at a break starts the next row"
    );
}

#[test]
fn the_caret_after_whitespace_that_hangs_past_a_full_row_stays_in_sight_at_its_edge() {
    let mut h = wrapped("");
    h.focus("ed").unwrap();
    h.type_text("ed", &"word".repeat(3)).unwrap();
    let mut before = 0.0;
    for typed in 0..80 {
        h.type_text("ed", if typed % 8 == 7 { "\t" } else { " " }).unwrap();
        let tree = h.tree().unwrap();
        let (editor_x, _, editor_w, _) = rect_of(&tree, "ed").unwrap();
        let (caret_x, _, caret_w, _) = rect_of(&tree, "ed-caret").unwrap();
        assert!(caret_x >= before, "never back while the row goes on");
        assert!(
            caret_x + caret_w <= editor_x + editor_w - 1.0,
            "after {typed} at {caret_x} of {editor_w}"
        );
        before = caret_x;
    }
    h.type_text("ed", "x").unwrap();
    let tree = h.tree().unwrap();
    let (row_x, row_y, ..) = rect_of(&tree, "ed-line-0-1").unwrap();
    let (caret_x, caret_y, ..) = rect_of(&tree, "ed-caret").unwrap();
    assert_eq!(caret_y, row_y, "a word that does not fit starts the next row");
    assert!((caret_x - row_x - CODE_CHAR_WIDTH).abs() < 1.0);
}

#[test]
fn a_selection_across_rows_of_a_wrapped_line_is_drawn_on_each_row() {
    let mut h = wrapped(&"word ".repeat(40));
    h.focus("ed").unwrap();
    h.press_key(Key::End, Modifiers::SHIFT).unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let boxes: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("ed-sel-0-0"))
        .collect();
    let rows = tree
        .nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("ed-line-0"))
        .count();
    assert_eq!(
        boxes.len(),
        rows,
        "{:?}",
        boxes.iter().map(|n| n.key.as_str()).collect::<Vec<_>>()
    );
}

#[test]
fn a_huge_wrapped_document_builds_only_the_rows_in_view_and_reaches_its_end() {
    let mut editor = Editor::new("");
    editor.append_sample_lines(100_000);
    let mut h = Harness::new(Notes {
        editor,
        reveal: 0,
        wrap: true,
    })
    .size(300, 240);
    assert!(h.tree().unwrap().nodes.len() < 200);
    h.focus("ed").unwrap();
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let (_, caret_y, ..) = rect_of(&tree, "ed-caret").expect("the caret row is built after jumping to the end");
    let (_, editor_y, _, editor_h) = rect_of(&tree, "ed").unwrap();
    assert!(
        caret_y >= editor_y && caret_y + CODE_ROW_HEIGHT <= editor_y + editor_h + 0.01,
        "{caret_y} in {editor_y}+{editor_h}"
    );
    assert!(tree.nodes.len() < 200);
}

#[test]
fn up_and_down_move_by_rows_in_a_wrapped_line() {
    let mut h = wrapped(&format!("{}\nnext", "word ".repeat(40)));
    h.focus("ed").unwrap();
    let tree = h.tree().unwrap();
    let first_row = text_of(&tree, "ed-line-0").unwrap().chars().count();
    let second_row = text_of(&tree, "ed-line-0-1").unwrap().chars().count();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(caret(&h), (0, first_row + 2), "down one row at the same x");
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(caret(&h), (0, first_row + second_row + 2));
    let selection = h.app().editor.selections().primary();
    assert_eq!(
        (selection.anchor, selection.head),
        (first_row + 2, first_row + second_row + 2)
    );
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    assert_eq!(caret(&h), (0, 2));
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(caret(&h).0, 1, "down from the last row reaches the next line");
}

#[test]
fn up_and_down_through_a_short_line_keep_the_x_the_caret_first_had() {
    let long = "word ".repeat(40);
    let mut h = wrapped(&format!("{long}\nab\n{long}"));
    h.focus("ed").unwrap();
    let tree = h.tree().unwrap();
    let rows = tree
        .nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("ed-line-0"))
        .count();
    for _ in 0..10 {
        h.press_key(Key::Right, Modifiers::NONE).unwrap();
    }
    for _ in 0..rows {
        h.press_key(Key::Down, Modifiers::NONE).unwrap();
    }
    assert_eq!(caret(&h), (1, 2), "the short line ends before the x");
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(caret(&h), (2, 10), "back at the x the caret first had");
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(caret(&h), (2, 1), "a move sideways sets a new x");
}

#[test]
fn text_being_composed_that_wraps_moves_the_next_line_down() {
    let mut h = wrapped(&format!("{}\nnext", "word ".repeat(5)));
    h.focus("ed").unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    h.ime_preedit(&"composed ".repeat(12), None).unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let rows = tree
        .nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("ed-line-0"))
        .count();
    assert!(rows > 1, "the composed text wraps");
    let (_, first_y, ..) = rect_of(&tree, "ed-line-0").unwrap();
    let (_, next_y, ..) = rect_of(&tree, "ed-line-1").unwrap();
    assert_eq!(next_y, first_y + rows as f32 * CODE_ROW_HEIGHT, "below every row of it");
    h.ime_commit(&"composed ".repeat(12)).unwrap();
    let tree = h.tree().unwrap();
    let (_, committed_y, ..) = rect_of(&tree, "ed-line-1").unwrap();
    assert_eq!(committed_y, next_y, "where it stays once committed");
}
