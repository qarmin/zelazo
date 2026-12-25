use zelazo_theme::{FontFamily, TextAdvances};

use super::*;
use crate::engine::lines;

const TEXTS: [&str; 17] = [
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
];

fn typographies() -> Vec<Typography> {
    let sans = Typography {
        family: FontFamily::Sans,
        size: 15.0,
        weight: 400,
        line_height: 21.0,
        letter_spacing: 0.0,
        italic: false,
        advances: TextAdvances::Fractional,
    };
    let uneven = Typography {
        family: FontFamily::Mono,
        size: 13.0,
        line_height: 17.3,
        letter_spacing: 0.7,
        ..sans
    };
    let pixel = Typography {
        advances: TextAdvances::Pixel,
        ..sans.clone()
    };
    vec![sans, uneven, pixel]
}

#[test]
fn paragraphs_set_one_by_one_are_the_text_set_whole() {
    let mut engine = TextEngine::new();
    for typography in typographies() {
        let style = StyleKey::of(&typography);
        for text in TEXTS {
            for width in [None, Some(1.0), Some(90.0), Some(4000.0)] {
                let layout = &mut engine.built(text, &style, &typography).layout;
                let whole = lines(layout, text, &typography, width);
                let joined = engine.shape(text, &typography, width);
                assert_eq!(*joined, whole, "{text:?} at {width:?} in {typography:?}");
            }
            let whole = engine.built(text, &style, &typography).widths;
            engine.widths.clear();
            assert_eq!(
                engine.content_widths(text, &typography),
                whole,
                "{text:?} in {typography:?}"
            );
        }
    }
}

#[test]
fn carets_of_paragraphs_are_those_of_the_text_set_whole() {
    let mut engine = TextEngine::new();
    for typography in typographies() {
        for text in TEXTS {
            for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
                for align in [TextAlign::Start, TextAlign::Center, TextAlign::End] {
                    for width in [90.0, 4000.0] {
                        let whole = engine.places_of_whole(text, &typography, width, align, direction);
                        let joined = engine.wrapped_carets(text, &typography, width, align, direction);
                        assert_eq!(*joined, *whole, "{text:?} at {width} {align:?} {direction:?}");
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
    let one_line = |engine: &mut TextEngine| {
        let before = engine.cached_shapes();
        engine.shape("first paragraph and more", typography, None);
        engine.cached_shapes() - before
    };
    let of_a_paragraph = one_line(&mut engine);
    engine.shape(&note(""), typography, None);
    let before = engine.cached_shapes();
    engine.shape(&note("!"), typography, None);
    assert_eq!(
        engine.cached_shapes() - before,
        of_a_paragraph + 1,
        "the paragraph and the whole"
    );
}

#[test]
fn the_ink_of_paragraphs_is_that_of_the_text_measured_whole() {
    let mut engine = TextEngine::new();
    for typography in typographies() {
        for text in TEXTS {
            for width in [None, Some(90.0)] {
                let joined = engine.shape(text, &typography, width);
                let kept = engine.extent(&joined);
                let measured = engine.glyphs_ink(&joined);
                assert_eq!(kept.is_some(), measured.is_some(), "{text:?}");
                let (Some(kept), Some(measured)) = (kept, measured) else {
                    continue;
                };
                let numbers = |ink: InkExtent| ink.corners.into_iter().chain([ink.above, ink.below]);
                assert!(
                    numbers(kept).zip(numbers(measured)).all(|(a, b)| (a - b).abs() < 0.01),
                    "{text:?} at {width:?}: {kept:?} is not {measured:?}"
                );
            }
        }
    }
}
