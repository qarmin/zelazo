use std::sync::Arc;

use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Node, Size, Token, WritingDirection};
use zelazo_layout::layout_window;
use zelazo_text::{
    OutlineCache, OutlineError, PathCommand, PositionedGlyph, SharedText, TextEngine, TextMeasure, glyph_path,
};
use zelazo_theme::{FontFamily, TextHinting, Theme, Typography};

mod placing;

fn typography(token: &str) -> Typography {
    Theme::dark()
        .typography(&Token::from(token))
        .expect("the dark theme defines this token")
}

fn body() -> Typography {
    typography("type.body")
}

fn mono() -> Typography {
    typography("type.mono")
}

fn semibold() -> Typography {
    typography("type.title")
}

#[test]
fn only_the_embedded_families_exist() {
    let mut names = TextEngine::new().family_names();
    names.sort();
    assert_eq!(names, ["JetBrains Mono", "Noto Sans"]);
}

#[test]
fn a_short_text_is_one_line_of_the_requested_line_height() {
    let shaped = TextEngine::new().shape("Hello", &body(), None);
    assert_eq!(shaped.lines.len(), 1);
    assert_eq!(shaped.height, 20.0);
    assert!(shaped.width > 20.0 && shaped.width < 60.0, "{}", shaped.width);
    let glyphs: Vec<u32> = shaped
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|g| g.id))
        .collect();
    assert_eq!(glyphs.len(), 5);
    assert!(glyphs.iter().all(|&id| id != 0), "no .notdef glyph for plain Latin");
}

#[test]
fn every_glyph_knows_the_byte_its_character_starts_at_also_on_later_lines_and_with_a_combining_mark() {
    let mut engine = TextEngine::new();
    let text = "ża\u{301}b cd";
    let shaped = engine.shape(text, &body(), Some(30.0));
    assert!(shaped.lines.len() > 1, "{:?}", shaped.lines);
    let bytes: Vec<u32> = shaped.runs.iter().flat_map(|run| &run.glyphs).map(|g| g.text).collect();
    let starts: Vec<u32> = text
        .char_indices()
        .filter(|(_, c)| !c.is_whitespace() && *c != '\u{301}')
        .map(|(at, _)| at as u32)
        .collect();
    let visible: Vec<u32> = bytes.iter().copied().filter(|at| starts.contains(at)).collect();
    assert_eq!(visible, starts, "{bytes:?}");
    assert!(bytes.windows(2).all(|pair| pair[0] <= pair[1]), "{bytes:?}");
}

#[test]
fn polish_letters_are_present_in_the_embedded_fonts() {
    let mut engine = TextEngine::new();
    for typography in [body(), mono(), semibold()] {
        let shaped = engine.shape("zażółć gęślą jaźń ĄĆĘŁŃÓŚŹŻ", &typography, None);
        let missing = shaped
            .runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .filter(|g| g.id == 0)
            .count();
        assert_eq!(missing, 0, "{typography:?}");
    }
}

#[test]
fn weights_pick_different_font_files_and_the_mono_family_is_fixed_pitch() {
    let mut engine = TextEngine::new();
    let regular = engine.shape("Weight", &body(), None);
    let bold = engine.shape(
        "Weight",
        &Typography {
            size: 14.0,
            ..semibold()
        },
        None,
    );
    let face = |text: &Arc<zelazo_text::ShapedText>| text.runs[0].face.id;
    assert_ne!(face(&regular), face(&bold));
    assert!(
        bold.width > regular.width,
        "semibold is wider: {} vs {}",
        bold.width,
        regular.width
    );
    let narrow = engine.shape("iiiiiiii", &mono(), None).width;
    let wide = engine.shape("WWWWWWWW", &mono(), None).width;
    assert_eq!(narrow, wide);
    assert_ne!(face(&regular), engine.shape("Weight", &mono(), None).runs[0].face.id);
}

#[test]
fn unknown_families_fall_back_to_the_embedded_sans() {
    let mut engine = TextEngine::new();
    let unknown = Typography {
        family: FontFamily::Named("Comic Nonexistent".into()),
        ..body()
    };
    let fallback = engine.shape("Hello", &unknown, None);
    let sans = engine.shape("Hello", &body(), None);
    assert_eq!(fallback.runs[0].face.id, sans.runs[0].face.id);
    assert_eq!(fallback.width, sans.width);
}

#[test]
fn narrow_widths_wrap_into_more_lines_and_never_exceed_the_limit() {
    let mut engine = TextEngine::new();
    let text = "the quick brown fox jumps over the lazy dog";
    let single = engine.shape(text, &body(), None);
    assert_eq!(single.lines.len(), 1);
    let wrapped = engine.shape(text, &body(), Some(120.0));
    assert!(wrapped.lines.len() >= 3, "{}", wrapped.lines.len());
    assert!(wrapped.width <= 120.0, "{}", wrapped.width);
    assert_eq!(wrapped.height, 20.0 * wrapped.lines.len() as f32);
    let baselines: Vec<f32> = wrapped.lines.iter().map(|l| l.baseline).collect();
    assert!(
        baselines.windows(2).all(|pair| (pair[1] - pair[0] - 20.0).abs() < 0.01),
        "{baselines:?}"
    );
}

#[test]
fn content_widths_bracket_every_wrapped_width() {
    let mut engine = TextEngine::new();
    let text = "short and a considerably longer word";
    let widths = engine.content_widths(text, &body(), WritingDirection::Ltr);
    assert!(widths.min > 0.0 && widths.min < widths.max, "{widths:?}");
    let longest_word = engine.shape("considerably", &body(), None).width;
    assert!(
        (widths.min - longest_word).abs() < 1.0,
        "{} vs {longest_word}",
        widths.min
    );
    assert!((widths.max - engine.shape(text, &body(), None).width).abs() < 1.0);
}

#[test]
fn shaping_is_cached_and_deterministic() {
    let mut engine = TextEngine::new();
    let first = engine.shape("same text", &body(), Some(200.0));
    assert!(Arc::ptr_eq(&first, &engine.shape("same text", &body(), Some(200.0))));
    let fresh = TextEngine::new().shape("same text", &body(), Some(200.0));
    assert_eq!(*first, *fresh);
    assert!(!Arc::ptr_eq(&first, &engine.shape("same text", &body(), Some(30.0))));
}

#[test]
fn glyph_positions_of_a_polish_sentence_are_pinned() {
    let shaped = TextEngine::new().shape("Hello, świat", &body(), None);
    let glyphs: Vec<(u32, f32)> = shaped
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|g| (g.id, (g.x * 100.0).round() / 100.0)))
        .collect();
    let expected = [
        (41, 0.0),
        (70, 10.37),
        (77, 18.27),
        (77, 21.88),
        (80, 25.49),
        (13, 33.96),
        (1, 37.72),
        (282, 41.36),
        (88, 48.06),
        (74, 59.07),
        (66, 62.68),
        (85, 70.53),
    ];
    assert_eq!(
        glyphs, expected,
        "a change here means Parley, harfrust or the embedded fonts changed text appearance"
    );
    assert_eq!(shaped.lines[0].baseline, 15.0, "ascent of the body style at 14px");
}

#[test]
fn outlines_are_y_down_and_closed_and_spaces_are_empty() {
    let mut engine = TextEngine::new();
    let shaped = engine.shape("A ", &body(), None);
    let run = &shaped.runs[0];
    let a = glyph_path(&run.face, run.glyphs[0].id, 100.0, TextHinting::Off).unwrap();
    assert!(
        matches!(a.commands.first(), Some(PathCommand::MoveTo(..)))
            && matches!(a.commands.last(), Some(PathCommand::Close))
    );
    let lowest = a
        .commands
        .iter()
        .filter_map(|c| match c {
            PathCommand::MoveTo(_, y) | PathCommand::LineTo(_, y) => Some(*y),
            _ => None,
        })
        .fold(f32::MAX, f32::min);
    assert!(
        lowest < -60.0,
        "the cap height is above the baseline, so y is negative: {lowest}"
    );
    assert!(
        glyph_path(&run.face, run.glyphs[1].id, 100.0, TextHinting::Smooth)
            .unwrap()
            .commands
            .is_empty()
    );
}

#[test]
fn missing_glyphs_and_broken_fonts_are_typed_errors() {
    let mut engine = TextEngine::new();
    let shaped = engine.shape("A", &body(), None);
    let face = &shaped.runs[0].face;
    assert!(matches!(
        glyph_path(face, 60_000, 12.0, TextHinting::Smooth),
        Err(OutlineError::NoGlyph { glyph: 60_000, .. })
    ));
    let broken = zelazo_text::FontFace::from_bytes_for_tests(vec![1, 2, 3]);
    assert!(matches!(
        glyph_path(&broken, 1, 12.0, TextHinting::Off),
        Err(OutlineError::BadFont { .. })
    ));
}

#[test]
fn the_outline_cache_returns_the_same_path_for_the_same_request() {
    let mut engine = TextEngine::new();
    let face = engine.shape("A", &body(), None).runs[0].face.clone();
    let mut cache = OutlineCache::default();
    let get = |cache: &mut OutlineCache, size, hinting| cache.get(&face, 36, size, hinting).unwrap();
    let (first, second) = (
        get(&mut cache, 14.0, TextHinting::Smooth),
        get(&mut cache, 14.0, TextHinting::Smooth),
    );
    assert!(Arc::ptr_eq(&first, &second));
    get(&mut cache, 28.0, TextHinting::Smooth);
    let plain = get(&mut cache, 14.0, TextHinting::Off);
    assert_eq!(cache.len(), 3);
    assert_ne!(first, plain, "hinting moves points of the outline");
}

#[test]
fn layout_uses_real_text_metrics_and_wraps_like_painting_will() {
    let theme = Theme::dark();
    let measure = TextMeasure::new(SharedText::new(), theme);
    let narrow = Node::container("narrow").layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(100.0),
            height: Dimension::Auto,
        },
        direction: FlexDirection::Column,
        align_items: zelazo_ir::Align::Start,
        ..LayoutStyle::default()
    });
    let root = Node::container("root")
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        })
        .child(narrow.child(Node::text("copy", "the quick brown fox jumps over the lazy dog")));
    let layout = layout_window(
        &root,
        Size {
            width: 400.0,
            height: 300.0,
        },
        &measure,
    );
    assert!(layout.diagnostics.is_empty(), "{:?}", layout.diagnostics);
    let copy = layout.get(&zelazo_ir::NodeKey::new("copy")).unwrap();
    assert!(copy.rect.width <= 100.0 && copy.rect.height >= 60.0, "{:?}", copy.rect);
    assert_eq!(copy.rect.height % 20.0, 0.0, "whole lines of the 20px body line height");
}

#[test]
fn caret_offsets_follow_the_shaped_clusters() {
    let mut engine = TextEngine::new();
    let plain = engine.caret_offsets("abc", &mono(), WritingDirection::Ltr);
    assert_eq!(plain.len(), 4);
    assert_eq!(plain[0], 0.0);
    let advance = plain[1];
    assert!((advance - 7.8).abs() < 0.01, "{advance}");
    assert!((plain[3] - 3.0 * advance).abs() < 0.01);
    assert!((plain[3] - engine.shape("abc", &mono(), None).width).abs() < 0.01);

    let combined = engine.caret_offsets("e\u{301}x", &mono(), WritingDirection::Ltr);
    assert_eq!(combined.len(), 4, "one offset per char boundary");
    assert!(
        (combined[3] - 2.0 * advance).abs() < 0.01,
        "a letter and its combining mark are one column: {combined:?}"
    );
    assert!(combined[1] > 0.0 && combined[1] < combined[2]);

    let proportional = engine.caret_offsets("iW", &body(), WritingDirection::Ltr);
    assert!(proportional[1] < proportional[2] - proportional[1], "{proportional:?}");
    assert_eq!(engine.caret_offsets("", &body(), WritingDirection::Ltr).as_ref(), [0.0]);
    let broken = engine.caret_offsets("ab\ncd", &mono(), WritingDirection::Ltr);
    assert_eq!(broken.len(), 6);
    assert!(broken.iter().all(|x| x.is_finite()));
}

#[test]
fn the_carets_of_a_line_bring_its_shaping_and_both_are_what_each_alone_gives() {
    let lines = ["    let x = 1;", "e\u{301}x \u{17c}\u{f3}\u{142}w", "", "ab\ncd"];
    for typography in [mono(), body()] {
        let mut together = TextEngine::new();
        let (mut carets_alone, mut lines_alone) = (TextEngine::new(), TextEngine::new());
        for (index, line) in lines.iter().enumerate() {
            let offsets = together.caret_offsets(line, &typography, WritingDirection::Ltr);
            assert_eq!(
                together.cached_shapes(),
                index + 1,
                "{line:?} is shaped with its carets"
            );
            assert_eq!(
                offsets,
                carets_alone.caret_offsets(line, &typography, WritingDirection::Ltr),
                "{line:?}"
            );
            let shaped = together.shape(line, &typography, None);
            assert_eq!(together.cached_shapes(), index + 1, "{line:?} is not shaped again");
            assert_eq!(shaped, lines_alone.shape(line, &typography, None), "{line:?}");
        }
        // Asked for in the other order the answers are the same too.
        for line in lines {
            let offsets = lines_alone.caret_offsets(line, &typography, WritingDirection::Ltr);
            assert_eq!(
                offsets,
                carets_alone.caret_offsets(line, &typography, WritingDirection::Ltr),
                "{line:?}"
            );
        }
    }
    let long = "word ".repeat(100);
    let mut engine = TextEngine::new();
    engine.caret_offsets(&long, &mono(), WritingDirection::Ltr);
    assert_eq!(
        engine.cached_shapes(),
        0,
        "a long text is shaped only when its lines are asked for"
    );
}

#[test]
fn runs_between_two_heights_hold_every_glyph_with_ink_there_and_few_others() {
    let mut engine = TextEngine::new();
    let text = "Ąg\u{301} jumps over\nthe lazy dog\n\n".repeat(100);
    let shaped = engine.shape(&text, &body(), Some(70.0));
    let ink = |run: &zelazo_text::GlyphRun| {
        let boxes = run.glyphs.iter().filter_map(|glyph| {
            let path = glyph_path(&run.face, glyph.id, run.font_size, TextHinting::Off).ok()?;
            let ys: Vec<f32> = (path.commands.iter())
                .filter_map(|command| match *command {
                    PathCommand::MoveTo(_, y)
                    | PathCommand::LineTo(_, y)
                    | PathCommand::QuadTo(.., y)
                    | PathCommand::CurveTo(.., y) => Some(y + glyph.y),
                    PathCommand::Close => None,
                })
                .collect();
            let top = ys.iter().copied().reduce(f32::min)?;
            Some((top, ys.iter().copied().fold(top, f32::max)))
        });
        boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    };
    let window = 100.0;
    for top in [-500.0, -50.0, 0.0, 333.0, shaped.height - 60.0, shaped.height + 200.0] {
        let bottom = top + window;
        let found = engine.runs_between(&shaped, top, bottom);
        let lines: Vec<usize> = found.iter().map(|run| run.line).collect();
        let needed: Vec<usize> = (shaped.runs.iter())
            .filter(|run| ink(run).is_some_and(|ink| ink.0 < bottom && ink.1 > top))
            .map(|run| run.line)
            .collect();
        assert!(
            needed.iter().all(|line| lines.contains(line)),
            "{needed:?} in {lines:?}"
        );
        let others = lines.iter().filter(|line| !needed.contains(line)).count();
        assert!(others <= 4, "{needed:?} in {lines:?}");
    }
    let blank = engine.shape(" \n ", &body(), None);
    assert_eq!(engine.glyphs_within(&blank, [0.0, 0.0, 100.0, 100.0]).count(), 0);
    assert!(engine.runs_between(&blank, 0.0, 100.0).is_empty());
}

#[test]
fn glyphs_within_a_window_hold_every_glyph_with_ink_there_and_few_others() {
    let mut engine = TextEngine::new();
    for text in [
        "ĄjW\u{301}\u{302} fĳ ".repeat(2000),
        "ab \u{5e9}\u{5dc}\u{5d5}\u{5dd} cd ".repeat(2000),
    ] {
        let shaped = engine.shape(&text, &body(), None);
        for left in [
            -50.0,
            0.0,
            777.5,
            shaped.width / 2.0,
            shaped.width - 60.0,
            shaped.width + 90.0,
        ] {
            let (right, bottom) = (left + 120.0, shaped.height);
            let found: Vec<&[PositionedGlyph]> = (engine.glyphs_within(&shaped, [left, 0.0, right, bottom]))
                .map(|(_, glyphs)| glyphs)
                .collect();
            let holds = |glyph: &PositionedGlyph| {
                found
                    .iter()
                    .any(|shown| shown.as_ptr_range().contains(&std::ptr::from_ref(glyph)))
            };
            for run in &shaped.runs {
                for glyph in &run.glyphs {
                    let Ok(path) = glyph_path(&run.face, glyph.id, run.font_size, TextHinting::Off) else {
                        continue;
                    };
                    let shows = path.commands.iter().any(|command| match *command {
                        PathCommand::MoveTo(x, _)
                        | PathCommand::LineTo(x, _)
                        | PathCommand::QuadTo(.., x, _)
                        | PathCommand::CurveTo(.., x, _) => (left..right).contains(&(x + glyph.x)),
                        PathCommand::Close => false,
                    });
                    assert!(!shows || holds(glyph), "{glyph:?} is not found from {left}");
                }
            }
            let count: usize = found.iter().map(|glyphs| glyphs.len()).sum();
            assert!(count < 80, "{count} glyphs from {left}");
        }
    }
}
