use zelazo_theme::{FontFamily, TextAdvances};

use super::*;
use crate::engine::lines;

const TEXTS: [&str; 24] = [
    "\n",
    "\n\n",
    "one line\n",
    "\nafter an empty one",
    "first\nsecond line, longer\n\nthird after an empty one\n",
    "trailing space \n leading space\n  two  \n",
    "a paragraph that is long enough to be wrapped at least twice in a narrow box\nshort\nanother long paragraph with 123 and kerning: AVATAR To Wo",
    "za\u{17c}\u{f3}\u{142}\u{107}\n\u{393}\u{3b5}\u{3b9}\u{3ac} \u{3c3}\u{3bf}\u{3c5}\ne\u{301}a\u{308}o\u{302}\n",
    "tab\tand\ttab\nunbreakable_word_wider_than_the_narrow_box\nx",
    "123\nabc\n456, 7\n",
    "\u{1F600} emoji\n\u{4F60}\u{597D} CJK\n",
    "windows\r\nline ends\r\n",
    "\r\n\r\nafter two empty ones, long enough to be wrapped in a narrow box\r\nand a line of unix\nlast",
    "a lone\rcarriage return\r\nand its end\r",
    "two of them\r\r\nin a row\n",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd}\nlatin\n\u{645}\u{631}",
    "a\u{2028}b\nc\u{85}\nd",
    "latin (12) Ty.\n\u{5e9}\u{5dc}\u{5d5}\u{5dd}, 12 abc.\n999+\n",
    "\u{5e9}\u{5dc} \u{5d5}\u{5dd} (12 abc)  \r\nlatin first, then \u{5dc}\u{5d5} 3.\r\n\r\n12:30, 14\nP.",
    "12.\n\u{645}\u{631} 12 34\n12 34\nTo.",
    "ab \u{202e}cd\nef\u{202c} gh\n\u{5d0}",
    "\u{2067}ab\ncd\u{2069} \u{5d0}\n\u{5d0}",
    "\u{200f}\nWay,\n",
    "\n\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e9}\u{5dc}\u{5d5}\u{5dd} long enough \u{5e9}\u{5dc}\u{5d5}\u{5dd} to be wrapped \u{5e9}\u{5dc}\u{5d5}\u{5dd}\nand \u{5dc} more of it",
];

/// `shaped` without the last bits of its places, which hang on what parley set before them.
fn rounded(mut shaped: ShapedText) -> ShapedText {
    let round = |x: &mut f32| *x = (*x * 1000.0).round() / 1000.0;
    round(&mut shaped.width);
    for line in &mut shaped.lines {
        round(&mut line.x);
        round(&mut line.width);
    }
    for glyph in shaped.runs.iter_mut().flat_map(|run| &mut run.glyphs) {
        round(&mut glyph.x);
    }
    shaped
}

/// The texts whose paragraphs are the same alone. parley spaces no Arabic letters, and takes digits for letters of the
/// paragraph before them.
fn texts_in(typography: &Typography) -> impl Iterator<Item = &'static str> {
    let spaced = typography.letter_spacing != 0.0;
    TEXTS
        .into_iter()
        .filter(move |text| !spaced || !text.contains('\u{645}'))
}

fn typographies() -> Vec<Typography> {
    let sans = Typography {
        family: FontFamily::Sans,
        size: 15.0,
        weight: 400,
        line_height: 21.0,
        letter_spacing: 0.0,
        italic: false,
        advances: TextAdvances::Fractional,
        parts: Vec::new(),
    };
    let uneven = Typography {
        family: FontFamily::Mono,
        size: 13.0,
        line_height: 17.3,
        letter_spacing: 0.7,
        ..sans.clone()
    };
    let pixel = Typography {
        advances: TextAdvances::Pixel,
        ..sans.clone()
    };
    vec![sans, uneven, pixel]
}

const BASES: [Base; 2] = [Base::Own, Base::Given(WritingDirection::Rtl)];

#[test]
fn paragraphs_set_one_by_one_are_the_text_set_whole() {
    let mut engine = TextEngine::new();
    for (typography, base) in typographies().iter().flat_map(|look| BASES.map(|base| (look, base))) {
        let style = StyleKey::of(typography);
        for text in texts_in(typography) {
            let note = format!("{text:?} on {base:?} in {typography:?}");
            for width in [None, Some(1.0), Some(90.0), Some(4000.0)] {
                let layout = &mut engine.built_on(text, &style, typography, base).layout;
                let whole = lines(layout, text, typography, width);
                let joined = engine.shape_on(text, typography, width, base);
                assert_eq!(
                    rounded(ShapedText::clone(&joined)),
                    rounded(whole),
                    "{note} at {width:?}"
                );
            }
            let whole = engine.built_on(text, &style, typography, base).widths;
            engine.widths.clear();
            assert_eq!(engine.content_widths_on(text, typography, base), whole, "{note}");
        }
    }
}

/// The places in `text` where a paragraph ends, as numbers of chars.
fn ends(text: &str) -> Vec<usize> {
    let chars: Vec<char> = text.chars().chain(['\n']).collect();
    let ends = |&at: &usize| chars[at] == '\n' || chars[at] == '\r';
    (0..chars.len()).filter(ends).collect()
}

#[test]
fn carets_of_paragraphs_are_those_of_the_text_set_whole() {
    let mut engine = TextEngine::new();
    for typography in typographies() {
        for text in texts_in(&typography) {
            for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
                let base = Base::in_area(direction);
                let from_right = base != Base::Own || engine.build(text, &typography).is_rtl();
                for align in [TextAlign::Start, TextAlign::Center, TextAlign::End] {
                    for width in [90.0, 4000.0] {
                        let note = format!("{text:?} at {width} {align:?} {direction:?}");
                        let mut whole = engine.places_of_whole(text, &typography, width, (align, direction, base));
                        let mut joined = engine
                            .wrapped_carets(text, &typography, width, align, direction)
                            .to_vec();
                        assert_eq!(joined.len(), whole.len(), "{note}");
                        // From the right the caret behind a paragraph stands where it does when the paragraph is alone.
                        for end in ends(text).into_iter().filter(|_| from_right) {
                            assert_eq!(joined[end].line, whole[end].line, "{note} behind {end}");
                            (joined[end], whole[end]) = Default::default();
                        }
                        assert_eq!(joined, whole, "{note}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_caret_behind_a_paragraph_in_an_area_from_the_right_stands_as_behind_the_same_text_alone() {
    let mut engine = TextEngine::new();
    let typography = &typographies()[0];
    let (align, direction) = (TextAlign::Start, WritingDirection::Rtl);
    for paragraph in ["abc", "abc.", "\u{5d0}\u{5d1}", "\u{5d0} ab", ""] {
        let alone = engine.wrapped_carets(paragraph, typography, 200.0, align, direction);
        let text = format!("{paragraph}\n\u{5d0}\n");
        let carets = engine.wrapped_carets(&text, typography, 200.0, align, direction);
        assert_eq!(carets[alone.len() - 1], alone[alone.len() - 1], "{paragraph:?}");
    }
}

#[test]
fn what_is_selected_of_paragraphs_is_that_of_the_text_set_whole() {
    let mut engine = TextEngine::new();
    for typography in typographies() {
        for text in texts_in(&typography) {
            let count = text.chars().count();
            for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
                let on = (direction, Base::in_area(direction));
                for wrapped in [None, Some((90.0, TextAlign::Start)), Some((4000.0, TextAlign::Center))] {
                    for chars in [0..count, 1..count.max(2) - 1, count / 2..count, 3..4] {
                        let whole = engine.spans_of_whole(text, &typography, &chars, wrapped, on);
                        let joined = engine.selected_spans(text, &typography, &chars, wrapped, direction);
                        assert_eq!(joined, whole, "{chars:?} of {text:?} at {wrapped:?} {direction:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_letter_typed_shapes_its_paragraph_alone() {
    let mut engine = TextEngine::new();
    let typography = &typographies()[0];
    let note = |typed: &str| format!("first paragraph\nsecond{typed}\nthird");
    let from_right = |typed: &str| format!("\u{5e9}\u{5dc} first\n\u{5d5}\u{5dd}{typed}\n\u{5dc} third");
    let one_line = |engine: &mut TextEngine| {
        let before = engine.cached_shapes();
        engine.shape("first paragraph and more", typography, None);
        engine.cached_shapes() - before
    };
    let of_a_paragraph = one_line(&mut engine);
    for note in [&note as &dyn Fn(&str) -> String, &from_right] {
        engine.shape(&note(""), typography, None);
        let before = engine.cached_shapes();
        engine.shape(&note("!"), typography, None);
        assert_eq!(
            engine.cached_shapes() - before,
            of_a_paragraph + 1,
            "the paragraph and the whole"
        );
    }
}

#[test]
fn the_ink_of_paragraphs_is_that_of_the_text_measured_whole() {
    let mut engine = TextEngine::new();
    for typography in typographies() {
        for text in texts_in(&typography) {
            for width in [None, Some(90.0)] {
                let joined = engine.shape(text, &typography, width);
                let kept = engine.extent(&joined);
                let measured = engine.glyphs_ink(&joined);
                assert_eq!(kept.is_some(), measured.is_some(), "{text:?}");
                let (Some(kept), Some(measured)) = (kept, measured) else {
                    continue;
                };
                let numbers = |ink: InkExtent| {
                    ink.corners
                        .into_iter()
                        .chain([ink.above, ink.below, ink.before, ink.after, ink.back])
                };
                assert!(
                    numbers(kept).zip(numbers(measured)).all(|(a, b)| (a - b).abs() < 0.01),
                    "{text:?} at {width:?}: {kept:?} is not {measured:?}"
                );
            }
        }
    }
}
