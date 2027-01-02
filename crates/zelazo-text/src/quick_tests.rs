use zelazo_theme::{FontFamily, Typography};

use super::*;
use crate::{TextEngine, engine::lines};

fn parley(engine: &mut TextEngine, text: &'static str, typography: &Typography) -> Expected {
    let mut layout = engine.build(text, typography);
    let measured = layout.calculate_content_widths();
    let widths = ContentWidths {
        min: measured.min,
        max: measured.max,
    };
    Expected {
        text,
        widths,
        shaped: lines(&mut layout, text, typography, None),
        wrapped: sample_widths(widths)
            .map(|width| (width, lines(&mut layout, text, typography, Some(width))))
            .into(),
    }
}

/// How far a wrapped text may differ from parley's: a break after a dash is measured a fraction of a pixel apart, and
/// parley 0.14 splits the glyphs of a line into other runs and picks another fallback font for a few characters.
const WRAP_TOLERANCE: f32 = 1.0;

fn assert_close(actual: &ShapedText, expected: &ShapedText, context: &str) {
    let close = |a: f32, b: f32| (a - b).abs() <= WRAP_TOLERANCE;
    assert!(
        close(actual.width, expected.width) && close(actual.height, expected.height),
        "{context}"
    );
    assert_eq!(actual.lines.len(), expected.lines.len(), "{context}");
    for (line, wanted) in actual.lines.iter().zip(&expected.lines) {
        let same = line.text == wanted.text
            && close(line.x, wanted.x)
            && close(line.baseline, wanted.baseline)
            && close(line.line_height, wanted.line_height);
        assert!(
            same && close(line.width, wanted.width),
            "{context}: {line:?} against {wanted:?}"
        );
    }
    let glyphs = |shaped: &ShapedText| {
        shaped
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(move |glyph| (run.line, run.font_size, *glyph)))
            .collect::<Vec<_>>()
    };
    let (actual, expected) = (glyphs(actual), glyphs(expected));
    assert_eq!(actual.len(), expected.len(), "{context}");
    for ((line, size, glyph), (wanted_line, wanted_size, wanted)) in actual.iter().zip(&expected) {
        let same = (line, size, glyph.text, glyph.y) == (wanted_line, wanted_size, wanted.text, wanted.y);
        assert!(
            same && close(glyph.x, wanted.x),
            "{context}: {glyph:?} against {wanted:?}"
        );
    }
}

fn typography(family: FontFamily, size: f32, weight: u16, italic: bool) -> Typography {
    Typography {
        family,
        size,
        weight,
        line_height: (size * 1.4).round(),
        letter_spacing: 0.0,
        italic,
        advances: TextAdvances::Fractional,
        features: Vec::new(),
        parts: Vec::new(),
    }
}

/// Up to `most_words` words of letters, digits and punctuation `qualifies` lets through, from a fixed seed.
fn corpus(count: usize, most_words: usize) -> Vec<&'static str> {
    const CHARS: &[char] = &[
        'a', 'b', 'e', 'f', 'i', 'l', 'o', 'r', 't', 'x', 'y', 'A', 'T', 'V', 'W', 'Y', '0', '1', '5', '9', '.', ',',
        ':', '-', '-', '/', '/', '_', '#', 'ą', 'ć', 'ę', 'ł', 'ń', 'ó', 'ś', 'ź', 'ż', 'Ż', 'Ł', 'é', 'ü', 'Ø', '(',
        ')', '[', ']', '{', '}', '%', '+', '!', '?', '"', '\'', ';', '=', '*', '&', '@', '<', '>', '$', '|', '\\', '~',
        '^', '`', '€', '–', '—', '…', '“', '”', '‘', '’', '•', '°', '±', '×', '«', '»', '¿', '¡', '½', '²', 'ª',
    ];
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % below as u64).unwrap()
    };
    (0..count)
        .map(|_| {
            let words = 1 + next(most_words);
            let text: Vec<String> = (0..words)
                .map(|_| (0..=next(9)).map(|_| CHARS[next(CHARS.len())]).collect())
                .collect();
            &*Box::leak(text.join(" ").into_boxed_str())
        })
        .collect()
}

#[test]
fn plain_labels_come_out_exactly_as_parley_sets_them() {
    let mut engine = TextEngine::new();
    let styles = [
        typography(FontFamily::Sans, 14.0, 400, false),
        typography(FontFamily::Sans, 13.5, 600, false),
        typography(FontFamily::Sans, 16.25, 500, false),
        typography(FontFamily::Sans, 20.0, 700, true),
        typography(FontFamily::Mono, 13.0, 400, false),
    ];
    let texts = corpus(3000, 4);
    let mut quick_styles = 0;
    for typography in &styles {
        let style = StyleKey::of(typography);
        let mut quick = Quick::default();
        quick.learn(&style, &SAMPLES.map(|sample| parley(&mut engine, sample, typography)));
        if quick.shape(&style, "x").is_none() {
            continue;
        }
        quick_styles += 1;
        for text in texts.iter().copied().filter(|text| qualifies(text, &style)) {
            let expected = parley(&mut engine, text, typography);
            let (shaped, widths) = quick.shape(&style, text).unwrap();
            assert_eq!(widths, expected.widths, "{text:?} in {typography:?}");
            assert_eq!(shaped, expected.shaped, "{text:?} in {typography:?}");
        }
    }
    assert_eq!(quick_styles, 4, "every upright style takes the quick path");
}

#[test]
fn texts_joined_from_kept_words_come_out_as_parley_sets_them() {
    let mut engine = TextEngine::new();
    let words = corpus(60, 1);
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % below as u64).unwrap()
    };
    let texts: Vec<&'static str> = (0..1500)
        .map(|_| {
            let text: Vec<&str> = (0..2 + next(5)).map(|_| words[next(words.len())]).collect();
            &*Box::leak(text.join(" ").into_boxed_str())
        })
        .collect();
    for typography in [
        typography(FontFamily::Sans, 14.0, 400, false),
        typography(FontFamily::Sans, 13.5, 600, false),
        typography(FontFamily::Mono, 13.0, 400, false),
    ] {
        let style = StyleKey::of(&typography);
        let mut quick = Quick::default();
        quick.learn(&style, &SAMPLES.map(|sample| parley(&mut engine, sample, &typography)));
        for text in texts.iter().copied().filter(|text| qualifies(text, &style)) {
            let expected = parley(&mut engine, text, &typography);
            let (shaped, widths) = quick.shape(&style, text).unwrap();
            assert_eq!(
                (shaped, widths),
                (expected.shaped, expected.widths),
                "{text:?} in {typography:?}"
            );
        }
        let kept = quick.faces[&style].as_ref().unwrap().words.joinable();
        assert!(kept > 40, "{kept} words of {typography:?} could be joined");
    }
}

#[test]
fn texts_cut_after_their_digits_come_out_as_parley_sets_them() {
    let mut engine = TextEngine::new();
    let neighbours = "aflrtxyAFLPTVWYŁŻ.,:-/_#()[]%+°€–…'\"";
    let mut texts: Vec<String> = neighbours
        .chars()
        .flat_map(|ch| (0..10).flat_map(move |digit| [format!("{ch}{digit}{ch}"), format!("{digit}{ch}{digit}")]))
        .collect();
    texts.extend((0..400_u32).map(|value| format!("{:05}", value * 7919 % 100_000)));
    texts.extend(
        [
            "12:30", "-3.25", "v1.2.10", "0x1F", "1st 2nd", "T1 7T", "A4 4A", "½1²", "1/2 km", "99%",
        ]
        .map(String::from),
    );
    for typography in [
        typography(FontFamily::Sans, 14.0, 400, false),
        typography(FontFamily::Sans, 13.5, 600, false),
        typography(FontFamily::Sans, 20.0, 700, false),
        typography(FontFamily::Mono, 13.0, 400, false),
    ] {
        let style = StyleKey::of(&typography);
        let mut quick = Quick::default();
        quick.learn(&style, &SAMPLES.map(|sample| parley(&mut engine, sample, &typography)));
        let mut checked = 0;
        for text in texts.iter().filter(|text| qualifies(text, &style)) {
            let text: &'static str = Box::leak(text.clone().into_boxed_str());
            let expected = parley(&mut engine, text, &typography);
            let Some((shaped, widths)) = quick.shape(&style, text) else {
                continue;
            };
            assert_eq!(
                (shaped, widths),
                (expected.shaped, expected.widths),
                "{text:?} in {typography:?}"
            );
            checked += 1;
        }
        assert!(checked > 700, "{checked} texts of {typography:?} checked");
    }
}

#[test]
fn plain_labels_break_into_the_lines_parley_breaks_them_into() {
    let mut engine = TextEngine::new();
    let styles = [
        typography(FontFamily::Sans, 14.0, 400, false),
        typography(FontFamily::Sans, 16.25, 500, false),
        typography(FontFamily::Sans, 20.0, 700, true),
        typography(FontFamily::Mono, 13.0, 400, false),
        Typography {
            line_height: 20.3,
            ..typography(FontFamily::Sans, 15.0, 400, false)
        },
    ];
    let texts = corpus(1500, 12);
    let mut wrapping_styles = 0;
    let mut broken = 0;
    for typography in &styles {
        let style = StyleKey::of(typography);
        let mut quick = Quick::default();
        quick.learn(&style, &SAMPLES.map(|sample| parley(&mut engine, sample, typography)));
        if quick.wrap(&style, "x", 10.0).is_none() {
            continue;
        }
        wrapping_styles += 1;
        for text in texts.iter().copied().filter(|text| qualifies(text, &style)) {
            let mut layout = engine.build(text, typography);
            let measured = layout.calculate_content_widths();
            let (min, max) = (measured.min, measured.max);
            let widths = [
                0.0,
                1.0,
                min,
                min.ceil(),
                min.floor(),
                f32::midpoint(min, max),
                max * 0.3,
                max.ceil(),
                max,
            ];
            for width in widths {
                let expected = lines(&mut layout, text, typography, Some(width));
                broken += usize::from(expected.lines.len() > 1);
                let wrapped = quick.wrap(&style, text, width).unwrap();
                assert_close(&wrapped, &expected, &format!("{text:?} at {width} in {typography:?}"));
            }
        }
    }
    assert_eq!(wrapping_styles, 4, "every upright style breaks lines on the quick path");
    assert!(broken > 5000, "only {broken} texts took more than one line");
}

#[test]
fn long_texts_come_out_as_parley_sets_them_on_one_line_and_broken() {
    let mut engine = TextEngine::new();
    let typography = typography(FontFamily::Sans, 14.0, 400, false);
    let style = StyleKey::of(&typography);
    let mut quick = Quick::default();
    quick.learn(&style, &SAMPLES.map(|sample| parley(&mut engine, sample, &typography)));
    let words = corpus(400, 12).join(" ");
    let letters: String = (0..20_000_u32)
        .map(|index| match index % 8 {
            0 => ' ',
            _ => char::from(b'a' + u8::try_from(index * 7 % 26).unwrap()),
        })
        .collect();
    for text in [words.as_str(), letters.trim()] {
        assert!(qualifies(text, &style));
        let mut layout = engine.build(text, &typography);
        let measured = layout.calculate_content_widths();
        let (shaped, widths) = quick.shape(&style, text).unwrap();
        assert_eq!((widths.min, widths.max), (measured.min, measured.max));
        assert_eq!(shaped, lines(&mut layout, text, &typography, None));
        for width in [measured.min, 97.5, 333.0, 1201.25, measured.max * 0.4] {
            let expected = lines(&mut layout, text, &typography, Some(width));
            assert!(expected.lines.len() > 1);
            assert_close(
                &quick.wrap(&style, text, width).unwrap(),
                &expected,
                &format!("at {width}"),
            );
        }
    }
}

#[test]
fn only_plain_single_line_words_qualify() {
    let style = StyleKey::of(&typography(FontFamily::Sans, 14.0, 400, false));
    for text in [
        "Save",
        "Button 12 f345",
        "00123",
        "e.g. 1,5: x",
        "item-0001234-ab12",
        "zażółć",
        "5.5/a b-c #_",
        "(a)",
        "50%",
        "+1",
        "\u{201c}Fill\u{201d} level: 45% [max] \u{2026}",
    ] {
        assert!(qualifies(text, &style), "{text:?}");
    }
    for text in [
        "",
        " lead",
        "trail ",
        "two  spaces",
        "line\nbreak",
        "tab\tx",
        "a\u{301}",
        "\u{3b1}",
        "2\u{b5}s",
        "\u{a9} 2026",
        "a\u{a0}b",
        "a\u{ad}b",
        "\u{2248}",
    ] {
        assert!(!qualifies(text, &style), "{text:?}");
    }
    let mut spaced = typography(FontFamily::Sans, 14.0, 400, false);
    spaced.letter_spacing = 0.5;
    assert!(!qualifies("Save", &StyleKey::of(&spaced)));
    spaced.letter_spacing = 0.0;
    spaced.advances = TextAdvances::Pixel;
    assert!(!qualifies("Save", &StyleKey::of(&spaced)));
}

#[test]
fn only_a_font_whose_lookups_never_reach_the_space_shapes_words_alone() {
    let alone = |bytes: &[u8]| alone::shapes_alone(&skrifa::raw::FontRef::new(bytes).unwrap(), ' ');
    assert!(alone(crate::fonts::NOTO_SANS_REGULAR));
    assert!(alone(crate::fonts::NOTO_SANS_SEMIBOLD));
    assert!(
        !alone(crate::fonts::JETBRAINS_MONO_REGULAR),
        "its contextual alternates look across spaces"
    );
}

#[test]
fn digits_no_lookup_reaches_are_where_texts_are_cut() {
    let digits = |bytes: &[u8]| {
        let font = skrifa::raw::FontRef::new(bytes).unwrap();
        ('0'..='9').filter(|&digit| alone::shapes_alone(&font, digit)).count()
    };
    assert_eq!(digits(crate::fonts::NOTO_SANS_REGULAR), 10);
    assert_eq!(digits(crate::fonts::NOTO_SANS_SEMIBOLD), 10);
    let style = StyleKey::of(&typography(FontFamily::Sans, 14.0, 400, false));
    let mut engine = TextEngine::new();
    let mut quick = Quick::default();
    quick.learn(
        &style,
        &SAMPLES.map(|sample| parley(&mut engine, sample, &typography(FontFamily::Sans, 14.0, 400, false))),
    );
    for text in ["12345", "67890", "x9y"] {
        quick.shape(&style, text).unwrap();
    }
    let words = &quick.faces[&style].as_ref().unwrap().words;
    assert!(('0'..='9').all(|digit| words.holds(&digit.to_string())));
    assert!(words.holds("x9") && !words.holds("12345"));
}

#[test]
fn a_tab_is_set_as_a_space_not_as_a_missing_glyph() {
    let mut engine = TextEngine::new();
    let style = typography(FontFamily::Sans, 14.0, 400, false);
    let tabbed = engine.shape("a\tb", &style, None);
    let spaced = engine.shape("a b", &style, None);
    let ids = |shaped: &ShapedText| -> Vec<u32> {
        shaped
            .runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .map(|glyph| glyph.id)
            .collect()
    };
    assert_eq!(ids(&tabbed), ids(&spaced));
}
