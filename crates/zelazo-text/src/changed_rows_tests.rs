use std::sync::Arc;

use zelazo_theme::{FontFamily, TextAdvances, Typography};

use super::*;

const LINE: f32 = 20.0;

fn shape(engine: &mut TextEngine, text: &str) -> Arc<ShapedText> {
    let typography = Typography {
        family: FontFamily::Sans,
        size: 14.0,
        weight: 400,
        line_height: LINE,
        letter_spacing: 0.0,
        italic: false,
        advances: TextAdvances::Fractional,
        features: Vec::new(),
        parts: Vec::new(),
    };
    engine.shape(text, &typography, Some(300.0))
}

/// The lines whose middle lies in the changed rows.
fn changed(before: &str, after: &str) -> Vec<usize> {
    let mut engine = TextEngine::new();
    let texts = [before, after].map(|text| shape(&mut engine, text));
    let Some((top, bottom)) = engine.changed_rows((&texts[0], &texts[1]), |_, _| true) else {
        return Vec::new();
    };
    let middle = |line: &usize| (*line as f32 + 0.5) * LINE;
    let lines = texts[0].lines.len().max(texts[1].lines.len());
    (0..lines)
        .filter(|line| (top..bottom).contains(&middle(line)))
        .collect()
}

#[test]
fn a_letter_changes_its_line_and_a_new_line_all_below() {
    assert_eq!(changed("one\ntwo\nthree\nfour", "one\ntwo!\nthree\nfour"), [1]);
    assert_eq!(changed("one\ntwo\nthree\nfour", "one\ntwo\n\nthree\nfour"), [2, 3, 4]);
    assert_eq!(changed("one\ntwo\nthree\nfour", "one\nthree\nfour"), [1, 2, 3]);
    assert_eq!(changed("one\ntwo", "one\ntwo\nthree"), [2]);
    assert_eq!(changed("one\ntwo\nthree", "ONE\ntwo\nTHREE"), [0, 1, 2]);
    assert_eq!(changed("", "one\ntwo"), [0, 1]);
}

#[test]
fn what_leaves_no_ink_changes_nothing() {
    assert_eq!(changed("one\ntwo", "one\ntwo\n\n"), [0_usize; 0]);
    assert_eq!(changed("", ""), [0_usize; 0]);
}

#[test]
fn a_color_that_changed_is_a_change_of_its_line() {
    let mut engine = TextEngine::new();
    let text = shape(&mut engine, "one\ntwo\nthree");
    let two = 4..7;
    let rows = engine.changed_rows((&text, &text), |before, _| !two.contains(&before));
    let (top, bottom) = rows.expect("a change");
    assert!(top > 0.5 * LINE && top < 1.2 * LINE && bottom > 1.5 * LINE && bottom < 2.5 * LINE);
}
