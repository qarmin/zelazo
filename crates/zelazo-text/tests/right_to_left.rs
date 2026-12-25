//! Hebrew words measured, cut and selected. No embedded font has the letters, so each is the box of a missing glyph,
//! as wide as any column of the mono font.

use std::num::NonZeroU8;

use zelazo_ir::{TextAlign, TextOverflow, TextPlacement, Token, WritingDirection};
use zelazo_text::TextEngine;
use zelazo_theme::{TextAdvances, Theme, Typography};

const WORD: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";

fn mono() -> Typography {
    Theme::dark()
        .typography(&Token::from("type.mono"))
        .expect("the mono type")
}

fn columns(offsets: &[f32], advance: f32) -> Vec<f32> {
    offsets.iter().map(|x| (x / advance).round()).collect()
}

#[test]
fn a_caret_after_the_last_letter_stands_where_the_next_one_goes() {
    let mut engine = TextEngine::new();
    let letter = engine.shape(WORD, &mono(), None).width / 4.0;
    let offsets = engine.caret_offsets(WORD, &mono(), WritingDirection::Ltr);
    assert_eq!(columns(&offsets, letter), [4.0, 3.0, 2.0, 1.0, 0.0]);
    let places = engine.wrapped_carets(WORD, &mono(), 500.0, TextAlign::Start, WritingDirection::Ltr);
    let places: Vec<f32> = places.iter().map(|place| place.x).collect();
    assert_eq!(places, *offsets);
}

#[test]
fn a_cut_text_keeps_as_many_letters_as_fit() {
    let mut engine = TextEngine::new();
    let line = WORD.repeat(5);
    let letter = engine.shape(WORD, &mono(), None).width / 4.0;
    let dots = engine.shape("\u{2026}", &mono(), None).width;
    let room = 6.5 * letter + dots;
    let kept = |text: &str| text.chars().filter(|&ch| ch != '\u{2026}' && ch != '\n').count();
    assert_eq!(kept(&engine.elide(&line, &mono(), room, WritingDirection::Ltr)), 6);
    assert_eq!(
        kept(&engine.elide_middle(&line, &mono(), room, WritingDirection::Ltr)),
        6
    );
    let two = engine.elide_lines(
        &line,
        &mono(),
        Some(room),
        NonZeroU8::new(2).unwrap(),
        WritingDirection::Ltr,
    );
    let rows: Vec<usize> = two.lines().map(kept).collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0] >= 6 && rows[1] == 6, "{rows:?}");
}

#[test]
fn a_selection_over_a_change_of_direction_has_a_part_on_each_side() {
    let mut engine = TextEngine::new();
    let text = format!("ab {WORD} cd");
    let letter = engine.shape("0", &mono(), None).width;
    let mut parts = |chars, wrapped| -> Vec<(u32, f32, f32)> {
        let spans = engine.selected_spans(&text, &mono(), &chars, wrapped, WritingDirection::Ltr);
        let column = |x: f32| (x / letter).round();
        let part = |span: &zelazo_text::SelectedSpan| (span.line, column(span.left), column(span.right));
        spans.iter().map(part).collect()
    };
    assert_eq!(parts(1..5, None), [(0, 1.0, 3.0), (0, 5.0, 7.0)]);
    assert_eq!(parts(0..10, None), [(0, 0.0, 10.0)], "all of it is one part");
    assert_eq!(parts(4..4, None), []);
    let narrow = 7.5 * letter;
    let start = parts(1..9, Some((narrow, TextAlign::Start)));
    assert_eq!(start, [(0, 1.0, 8.0), (1, 0.0, 1.0)], "the space at the end hangs");
    let end = parts(8..9, Some((8.0 * letter, TextAlign::End)));
    assert_eq!(end, [(1, 6.0, 7.0)]);
}

#[test]
fn what_is_selected_lies_under_its_glyphs_whatever_the_area_and_the_alignment() {
    let mut engine = TextEngine::new();
    let texts = [
        WORD.to_owned(),
        "abc".to_owned(),
        "abc.".to_owned(),
        "12:30".to_owned(),
        format!("ab {WORD}"),
        format!("{WORD} ab, 12!"),
        format!("ab {WORD} cd\n{WORD} {WORD} ef {WORD}"),
        "one two three. four".to_owned(),
    ];
    let snapped = Typography {
        advances: TextAdvances::Pixel,
        ..mono()
    };
    for typography in [mono(), snapped] {
        for text in &texts {
            for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
                for align in [TextAlign::Start, TextAlign::Center, TextAlign::End] {
                    for width in [70.0, 300.0] {
                        let note = format!("{text:?} {direction:?} {align:?} {width}");
                        let placement = TextPlacement {
                            align,
                            direction: Some(direction),
                            ..TextPlacement::default()
                        };
                        let painted = engine.shape_placed(text, &typography, (width, 0.0, None), placement);
                        let carets = engine.wrapped_carets(text, &typography, width, align, direction);
                        for (index, (byte, letter)) in text.char_indices().enumerate() {
                            let glyphs = painted
                                .runs
                                .iter()
                                .flat_map(|run| run.glyphs.iter().map(move |glyph| (run.line, glyph)));
                            let Some((line, glyph)) = glyphs.into_iter().find(|(_, glyph)| glyph.text as usize == byte)
                            else {
                                continue;
                            };
                            let chars = index..index + 1;
                            let wrapped = Some((width, align));
                            let spans = engine.selected_spans(text, &typography, &chars, wrapped, direction);
                            let [span] = spans[..] else {
                                assert!(letter == '\n', "{note}: {spans:?} at {byte}");
                                continue;
                            };
                            assert_eq!(span.line as usize, line, "{note} at {byte}");
                            assert!(
                                (span.left - glyph.x).abs() < 0.6,
                                "{note} at {byte}: {span:?}, painted at {}",
                                glyph.x
                            );
                            let inside = span.left > -0.6 && span.right < width + 0.6;
                            assert!(inside || letter == ' ', "{note} at {byte}: {span:?}");
                            let caret = carets[index];
                            assert_eq!(caret.line as usize, line, "{note} at {byte}");
                            let at_edge = [span.left, span.right].iter().any(|edge| (edge - caret.x).abs() < 0.6);
                            assert!(at_edge, "{note} at {byte}: {caret:?} of {span:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_caret_behind_latin_letters_in_an_area_from_the_right_stands_where_the_next_one_goes() {
    let mut engine = TextEngine::new();
    let letter = engine.shape("0", &mono(), None).width;
    let mut last = |text: &str| {
        let offsets = engine.caret_offsets(text, &mono(), WritingDirection::Rtl);
        offsets.last().map(|x| (x / letter).round())
    };
    assert_eq!(last(""), Some(0.0));
    assert_eq!(last("abc"), Some(3.0));
    assert_eq!(last("abc."), Some(0.0), "the full stop stands left of the word");
    assert_eq!(last(&format!("abc {WORD}")), Some(0.0));
    assert_eq!(last(WORD), Some(0.0));
    let places = engine.wrapped_carets("ab\n", &mono(), 200.0, TextAlign::Start, WritingDirection::Rtl);
    assert_eq!(
        places.last().map(|place| (place.x, place.line)),
        Some((200.0, 1)),
        "a new line begins at the right"
    );
}

#[test]
fn a_line_that_ends_in_a_space_is_selected_where_it_is_painted() {
    let mut engine = TextEngine::new();
    for text in ["abc ", &format!("{WORD} "), &format!("ab {WORD} 12 ")] {
        let painted = engine.shape_rtl(text, &mono(), None);
        for (index, (byte, _)) in text.char_indices().enumerate() {
            let mut glyphs = painted.runs.iter().flat_map(|run| &run.glyphs);
            let glyph = glyphs.find(|glyph| glyph.text as usize == byte).expect("a glyph");
            let spans = engine.selected_spans(text, &mono(), &(index..index + 1), None, WritingDirection::Rtl);
            assert_eq!(spans.len(), 1, "{text:?} at {byte}");
            assert!(
                (spans[0].left - glyph.x).abs() < 0.6,
                "{text:?} at {byte}: {spans:?}, {}",
                glyph.x
            );
        }
    }
}

#[test]
fn carets_in_an_area_from_the_right_leave_the_whole_pixel_widths_of_a_text_alone() {
    let snapped = Typography {
        advances: TextAdvances::Pixel,
        size: 13.3,
        ..mono()
    };
    let text = "three words here";
    let widths = TextEngine::new().content_widths(text, &snapped, WritingDirection::Ltr);
    let mut engine = TextEngine::new();
    engine.caret_offsets(text, &snapped, WritingDirection::Rtl);
    assert_eq!(engine.content_widths(text, &snapped, WritingDirection::Ltr), widths);
}

#[test]
fn a_line_from_the_right_is_cut_only_when_it_has_to_be_and_fits_its_box_then() {
    let body = Theme::dark().typography(&Token::from("type.body")).unwrap();
    let pixel = Typography {
        advances: TextAdvances::Pixel,
        ..body.clone()
    };
    let texts = [
        "\"Way\" to \"Ty\"",
        "Model P.",
        "illicit willful fill",
        "AVATAR Wave 12:30, To.",
        &format!("{WORD} P. {WORD} \"T\" {WORD}"),
    ];
    let mut engine = TextEngine::new();
    for (typography, text) in [body, pixel].iter().flat_map(|look| texts.map(|text| (look, text))) {
        for overflow in [
            TextOverflow::Ellipsis,
            TextOverflow::EllipsisMiddle,
            TextOverflow::EllipsisAfter(NonZeroU8::MIN),
        ] {
            let direction = WritingDirection::Rtl;
            let placement = TextPlacement {
                overflow,
                direction: Some(direction),
                ..TextPlacement::default()
            };
            let (whole, height) = engine.measure(text, typography, None, overflow, direction);
            let note = format!("{text:?} {overflow:?} {:?}", typography.advances);
            let painted = engine.shape_placed(text, typography, (whole.ceil(), height, None), placement);
            assert!(painted.hidden.is_empty(), "{note}: {:?} is left out", painted.hidden);
            for step in 20_u8.. {
                let width = f32::from(step);
                if width >= whole {
                    break;
                }
                let painted = engine.shape_placed(text, typography, (width, height, None), placement);
                assert!(painted.width <= width + 0.99, "{note}: {} in {width}", painted.width);
            }
        }
    }
}
