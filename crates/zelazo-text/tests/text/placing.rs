use std::sync::Arc;

use zelazo_ir::{TextAlign, TextOverflow, TextPlacement};
use zelazo_text::{ShapedText, TextEngine};

use crate::*;

#[test]
fn the_shape_cache_keeps_the_texts_of_a_page_of_a_thousand_widgets_across_frames() {
    let mut engine = TextEngine::new();
    let style = body();
    let texts: Vec<String> = (0..4000).map(|index| format!("Button {index}")).collect();
    for text in &texts {
        engine.shape(text, &style, None);
    }

    let held = engine.cached_shapes();
    for text in &texts {
        engine.shape(text, &style, None);
    }

    assert_eq!(held, texts.len(), "every text shaped once is held");
    assert_eq!(
        engine.cached_shapes(),
        held,
        "a second frame over the same texts adds nothing and wipes nothing"
    );
}

#[test]
fn a_text_that_fits_shares_its_shaping_with_the_unlimited_one_and_a_wrapped_text_does_not() {
    let mut engine = TextEngine::new();
    let style = body();
    let unlimited = engine.shape("Hello", &style, None);

    let wide = engine.shape("Hello", &style, Some(500.0));
    let narrow = engine.shape("Hello there, this wraps", &style, Some(60.0));
    let narrow_unlimited = engine.shape("Hello there, this wraps", &style, None);

    assert!(Arc::ptr_eq(&unlimited, &wide), "it fits, so it is the same shaping");
    assert!(narrow.lines.len() > 1, "a narrow limit wraps");
    assert!(!Arc::ptr_eq(&narrow, &narrow_unlimited));
    assert_eq!(narrow_unlimited.lines.len(), 1);
}

#[test]
fn a_placed_text_is_moved_by_whole_pixels_to_the_middle_or_the_end_of_its_box() {
    let mut engine = TextEngine::new();
    let start = engine.shape("Hello", &body(), Some(200.0));
    let same = engine.shape_placed("Hello", &body(), (200.0, 60.0, None), TextPlacement::default());
    assert!(Arc::ptr_eq(&start, &same), "nothing to move: the very text");
    let centred = engine.shape_placed("Hello", &body(), (200.0, 60.0, None), TextPlacement::CENTER);
    let (first, moved) = (start.runs[0].glyphs[0], centred.runs[0].glyphs[0]);
    assert_eq!(moved.x - first.x, ((200.0 - start.width) / 2.0).round());
    assert_eq!(moved.y - first.y, ((60.0 - start.height) / 2.0).round());
    let end = TextPlacement {
        align: TextAlign::End,
        vertical: TextAlign::End,
        ..TextPlacement::default()
    };
    let ended = engine.shape_placed("Hello", &body(), (200.0, 60.0, None), end);
    assert_eq!(ended.runs[0].glyphs[0].x - first.x, (200.0 - start.width).round());
    assert_eq!(ended.runs[0].glyphs[0].y - first.y, (60.0 - start.height).round());
    assert!(Arc::ptr_eq(
        &centred,
        &engine.shape_placed("Hello", &body(), (200.0, 60.0, None), TextPlacement::CENTER)
    ));
    // Each line of a wrapped text is centred by its own width.
    let text = "one two three four five six seven";
    let wrapped = engine.shape(text, &body(), Some(90.0));
    let lines = engine.shape_placed(text, &body(), (90.0, 400.0, None), TextPlacement::CENTER);
    assert!(wrapped.lines.len() > 2);
    for (index, line) in wrapped.lines.iter().enumerate() {
        let of_line = |shaped: &ShapedText| shaped.runs.iter().find(|run| run.line == index).unwrap().glyphs[0].x;
        assert_eq!(of_line(&lines) - of_line(&wrapped), ((90.0 - line.width) / 2.0).round());
    }
}

#[test]
fn each_line_of_a_wrapped_text_ends_at_the_right_edge_or_stands_in_the_middle_without_the_space_it_broke_at() {
    let mut engine = TextEngine::new();
    let text = "Distance Prescription and a few more words";
    let width = 110.0;
    let wrapped = engine.shape(text, &body(), Some(width));
    assert!(wrapped.lines.len() > 2, "{:?}", wrapped.lines);
    for (align, share) in [(TextAlign::End, 1.0), (TextAlign::Center, 0.5)] {
        let placement = TextPlacement {
            align,
            ..TextPlacement::default()
        };
        let placed = engine.shape_placed(text, &body(), (width, 200.0, None), placement);
        for (index, line) in wrapped.lines.iter().enumerate() {
            let words = text.get(line.text.clone()).unwrap().trim_end();
            let alone = engine.shape(words, &body(), None).width;
            let start = placed.runs.iter().find(|run| run.line == index).unwrap().glyphs[0].x;
            let edge = start + alone * share;
            assert!(
                (edge - width * share).abs() <= 0.5,
                "{align:?} line {index} {words:?}: {edge}"
            );
        }
    }
}

#[test]
fn a_text_that_does_not_fit_on_its_line_ends_in_an_ellipsis_or_is_left_to_be_cut() {
    let mut engine = TextEngine::new();
    let text = "A rather long label that will not fit";
    let whole = engine.shape(text, &body(), None);
    assert_eq!(
        &*engine.elide(text, &body(), whole.width + 1.0, WritingDirection::Ltr),
        text
    );
    let ellipsis = TextPlacement {
        overflow: TextOverflow::Ellipsis,
        ..TextPlacement::default()
    };
    for width in [40.0, 80.0, 120.0, 200.0] {
        let shown = engine.elide(text, &body(), width, WritingDirection::Ltr);
        assert!(shown.ends_with('\u{2026}') && shown.len() < text.len(), "{shown}");
        assert!(!shown.contains(" \u{2026}"), "no space before the ellipsis: {shown:?}");
        let shaped = engine.shape_placed(text, &body(), (width, 20.0, None), ellipsis);
        assert!(
            shaped.width <= width && shaped.lines.len() == 1,
            "{width}: {}",
            shaped.width
        );
        // One more character would not fit.
        let mut kept = shown.chars().count();
        while text.chars().nth(kept - 1) == Some(' ') {
            kept += 1;
        }
        let longer: String = text.chars().take(kept).chain(['\u{2026}']).collect();
        assert!(engine.shape(&longer, &body(), None).width > width, "{longer}");
    }
    assert_eq!(&*engine.elide(text, &body(), 1.0, WritingDirection::Ltr), "\u{2026}");
    assert_eq!(
        &*engine.elide("two\nlines", &body(), 500.0, WritingDirection::Ltr),
        "two\u{2026}"
    );
    let clip = TextPlacement {
        overflow: TextOverflow::Clip,
        ..TextPlacement::default()
    };
    let cut = engine.shape_placed(text, &body(), (60.0, 20.0, None), clip);
    assert_eq!(
        (cut.lines.len(), cut.width),
        (1, whole.width),
        "one line, cut by whoever paints it"
    );
    // The box a node asks for: one line, no wider than the room, and it gives way down to nothing.
    assert_eq!(
        engine.measure(text, &body(), Some(60.0), TextOverflow::Ellipsis, WritingDirection::Ltr),
        (60.0, whole.height)
    );
    assert_eq!(
        engine.measure(text, &body(), None, TextOverflow::Clip, WritingDirection::Ltr),
        (whole.width, whole.height)
    );
    assert!(
        engine
            .measure(text, &body(), Some(60.0), TextOverflow::Wrap, WritingDirection::Ltr)
            .1
            > whole.height
    );
}

#[test]
fn right_to_left_sets_neutrals_by_its_direction_and_starts_lines_at_the_right() {
    let mut engine = TextEngine::new();
    let ltr = engine.shape("999+", &body(), None);
    let rtl = engine.shape_rtl("999+", &body(), None);
    let first_glyph = |shaped: &ShapedText| {
        let mut glyphs: Vec<(f32, u32)> = shaped
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|glyph| (glyph.x, glyph.text)))
            .collect();
        glyphs.sort_by(|a, b| a.0.total_cmp(&b.0));
        glyphs.first().map(|(_, text)| *text)
    };
    assert_eq!(first_glyph(&ltr), Some(0), "left to right: 9 first");
    assert_eq!(first_glyph(&rtl), Some(3), "right to left: the + comes first on screen");
    assert!((ltr.width - rtl.width).abs() < 0.5);
    let placement = TextPlacement {
        direction: Some(zelazo_ir::WritingDirection::Rtl),
        ..TextPlacement::default()
    };
    let placed = engine.shape_placed("999+", &body(), (200.0, 20.0, None), placement);
    let line = &placed.lines[0];
    assert!(
        (line.x + line.width - 200.0).abs() < 1.0,
        "start is the right edge: {line:?}"
    );
}
