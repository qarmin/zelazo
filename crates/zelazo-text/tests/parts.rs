//! One text whose parts have faces and sizes of their own (`TextSpan::typography`).
use zelazo_ir::{TextAlign, TextOverflow, TextPlacement, TextSpan, WritingDirection};
use zelazo_text::{DecorationLine, ShapedText, TextEngine, part_bars};
use zelazo_theme::{TextAdvances, Theme, Typography};

const TEXT: &str = "See the manual of zelazo, then act.";

fn typography(spans: &[TextSpan]) -> Typography {
    let theme = Theme::dark();
    let mut whole = theme.typography_of(None).expect("the body style");
    theme.set_parts(&mut whole, spans, |unknown| panic!("{unknown:?}"));
    whole
}

fn bold(text: &str, part: &str) -> TextSpan {
    let start = text.find(part).expect("a part of the text");
    TextSpan::new(start..start + part.len()).typography("type.strong")
}

/// The bytes set in another face than the first glyph.
fn other_face(shaped: &ShapedText) -> Vec<u32> {
    let first = shaped.runs.first().map(|run| run.face.id);
    let runs = shaped.runs.iter().filter(|run| Some(run.face.id) != first);
    runs.flat_map(|run| run.glyphs.iter().map(|glyph| glyph.text)).collect()
}

#[test]
fn a_part_no_larger_than_the_text_leaves_its_lines_where_they_were() {
    let mut engine = TextEngine::new();
    let text = "plain\nwith code in it\ncode\nplain";
    let code = [11..15, 22..26].map(|part| TextSpan::new(part).typography("type.mono"));
    let lines = |engine: &mut TextEngine, spans: &[TextSpan]| {
        let shaped = engine.shape(text, &typography(spans), Some(300.0));
        shaped
            .lines
            .iter()
            .map(|line| (line.line_height, line.baseline))
            .collect::<Vec<_>>()
    };
    let plain = lines(&mut engine, &[]);
    assert_eq!(lines(&mut engine, &code), plain);
}

#[test]
fn a_part_takes_its_own_face_and_the_text_flows_on_behind_it() {
    let mut engine = TextEngine::new();
    for advances in [TextAdvances::Fractional, TextAdvances::Pixel] {
        let plain = Typography {
            advances,
            ..typography(&[])
        };
        let parted = Typography {
            advances,
            ..typography(&[bold(TEXT, "manual")])
        };
        let whole = engine.shape(TEXT, &plain, None);
        let shaped = engine.shape(TEXT, &parted, None);
        assert_eq!(other_face(&shaped), (8..14).collect::<Vec<u32>>());
        let wider = shaped.width - whole.width;
        assert!(wider > 0.0 || advances == TextAdvances::Pixel, "bold letters are wider");
        assert_eq!((shaped.height, shaped.lines.len()), (whole.height, 1));
        let glyphs: Vec<f32> = shaped
            .runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .map(|glyph| glyph.x)
            .collect();
        assert!(glyphs.is_sorted(), "one run behind the other: {glyphs:?}");
        assert_eq!(glyphs.len(), TEXT.len());
        let carets = engine.caret_offsets(TEXT, &parted, WritingDirection::Ltr);
        assert!((carets[TEXT.len()] - shaped.width).abs() < 0.01);
    }
}

#[test]
fn a_larger_part_makes_only_its_own_line_higher() {
    let mut engine = TextEngine::new();
    let text = "one\ntwo\nthree";
    let set = typography(&[TextSpan::new(4..7).typography("type.heading")]);
    let shaped = engine.shape(text, &set, Some(300.0));
    let heights: Vec<f32> = shaped.lines.iter().map(|line| line.line_height).collect();
    assert_eq!(heights, [20.0, 28.0, 20.0]);
    assert_eq!(shaped.height, 68.0);
}

#[test]
fn a_shortened_text_keeps_the_faces_of_what_is_left_and_of_nothing_else() {
    let mut engine = TextEngine::new();
    let set = typography(&[bold(TEXT, "See"), bold(TEXT, "act")]);
    let shown = |engine: &mut TextEngine, overflow, width| {
        let placement = TextPlacement {
            overflow,
            ..TextPlacement::default()
        };
        engine.shape_placed(TEXT, &set, (width, 60.0, None), placement)
    };
    let end = shown(&mut engine, TextOverflow::Ellipsis, 100.0);
    let bold_bytes = |shaped: &ShapedText| {
        let first = shaped.runs[0].face.id;
        let runs = shaped.runs.iter().filter(|run| run.face.id == first);
        runs.flat_map(|run| run.glyphs.iter().map(|glyph| glyph.text))
            .collect::<Vec<_>>()
    };
    assert_eq!(bold_bytes(&end), [0, 1, 2]);
    let middle = shown(&mut engine, TextOverflow::EllipsisMiddle, 100.0);
    assert_eq!(
        bold_bytes(&middle),
        [0, 1, 2, 31, 32, 33],
        "the bytes of the whole text"
    );
    let lines = shown(&mut engine, TextOverflow::EllipsisAfter(2.try_into().unwrap()), 60.0);
    assert_eq!((bold_bytes(&lines), lines.lines.len()), (vec![0, 1, 2], 2));
}

#[test]
fn a_line_under_a_part_runs_through_its_spaces_and_breaks_with_it() {
    let mut engine = TextEngine::new();
    let set = typography(&[bold(TEXT, "manual")]);
    let start = TEXT.find("manual").unwrap() as u32;
    let link = start..start + "manual of zelazo".len() as u32;
    let one = engine.shape(TEXT, &set, None);
    let bars = part_bars(&one, (0.0, 0.0), &link, DecorationLine::Underline);
    let carets = engine.caret_offsets(TEXT, &set, WritingDirection::Ltr);
    assert_eq!(bars.len(), 1, "{bars:?}");
    assert_eq!(bars[0].x, carets[link.start as usize].round());
    assert_eq!(bars[0].x + bars[0].width, carets[link.end as usize].round());
    let wrapped = engine.shape(TEXT, &set, Some(one.width / 2.0));
    let bars = part_bars(&wrapped, (0.0, 0.0), &link, DecorationLine::Underline);
    assert_eq!(bars.len(), 2, "{bars:?}");
    assert_eq!(bars[1].x, 0.0);
    let ends = bars
        .iter()
        .zip(&wrapped.lines)
        .all(|(bar, line)| bar.x + bar.width <= line.width.ceil());
    assert!(ends, "not under the space a line was broken after: {bars:?}");
}

#[test]
fn a_box_behind_a_part_is_wider_than_its_letters() {
    let mut engine = TextEngine::new();
    let shaped = engine.shape(TEXT, &typography(&[]), None);
    let bar = |line| part_bars(&shaped, (10.0, 5.0), &(8..14), line)[0];
    let (under, fill) = (bar(DecorationLine::Underline), bar(DecorationLine::Fill));
    assert_eq!((fill.x, fill.width), (under.x - 2.0, under.width + 4.0));
    assert!(fill.y >= 5.0 && fill.y + fill.height <= 25.0, "in its line: {fill:?}");
}

#[test]
fn a_part_that_ends_inside_a_letter_or_past_the_text_does_no_harm() {
    let mut engine = TextEngine::new();
    let text = "za\u{17c}\u{f3}\u{142}\u{107}";
    let set = typography(&[
        TextSpan::new(3..5).typography("type.strong"),
        TextSpan::new(8..90).typography("type.mono"),
        TextSpan::new(50..90).typography("type.mono"),
    ]);
    assert_eq!(engine.shape(text, &set, Some(40.0)).lines.len(), 1);
    let places = engine.wrapped_carets(text, &set, 40.0, TextAlign::Start, WritingDirection::Rtl);
    assert_eq!(places.len(), 7);
}
