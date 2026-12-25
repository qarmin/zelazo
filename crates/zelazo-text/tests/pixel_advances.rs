//! `TextAdvances::Pixel`: glyph advances and kerning rounded to whole pixels on their own, as Chrome on Linux sets text.

use zelazo_ir::{TextAlign, Token, WritingDirection};
use zelazo_text::{ShapedText, TextEngine};
use zelazo_theme::{TextAdvances, Theme, Typography};

const KERNED: &str = "AVATAR Wave Toy Playlist";
const PARAGRAPH: &str = "Material layouts wrap paragraphs of text at whole pixels, so every line here stays inside its box \
                         whatever the width, and AVATAR, Wave or Toy keep their kerning.";

fn body(advances: TextAdvances, letter_spacing: f32) -> Typography {
    let theme = Theme::light();
    Typography {
        advances,
        letter_spacing,
        ..theme.typography(&Token::from("type.body")).expect("the body style")
    }
}

fn pixel(advance: f32) -> f32 {
    ((advance * 64.0).round() / 64.0 + 0.5).floor()
}

fn xs(shaped: &ShapedText, line: usize) -> Vec<f32> {
    shaped
        .runs
        .iter()
        .filter(|run| run.line == line)
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.x))
        .collect()
}

fn is_whole(value: f32) -> bool {
    value.fract() == 0.0
}

#[test]
fn a_theme_rounds_the_advances_of_its_type_tokens() {
    let text = "format = 1\nname = \"chrome\"\nextends = \"light\"\ntext_advances = \"pixel\"\n";
    let theme = zelazo_theme::load(text).expect("a valid theme").theme;
    let typography = theme.typography(&Token::from("type.body")).expect("the body style");
    assert_eq!(typography.advances, TextAdvances::Pixel);
    let shaped = TextEngine::new().shape(KERNED, &typography, None);
    assert!(xs(&shaped, 0).into_iter().all(is_whole));
}

#[test]
fn every_glyph_stands_on_a_whole_pixel_with_its_own_advance_and_its_kerning_rounded_apart() {
    let mut engine = TextEngine::new();
    let fractional = engine.shape(KERNED, &body(TextAdvances::Fractional, 0.0), None);
    let rounded = engine.shape(KERNED, &body(TextAdvances::Pixel, 0.0), None);
    let run = &fractional.runs[0];
    let font = skrifa::FontRef::from_index(run.face.bytes(), run.face.index).expect("the font");
    let metrics = skrifa::MetadataProvider::glyph_metrics(
        &font,
        skrifa::instance::Size::new(run.font_size),
        skrifa::instance::LocationRef::default(),
    );
    let shaped_x = xs(&fractional, 0);
    let mut kerned_pairs = 0;
    let mut expected = vec![0.0];
    for (index, glyph) in run.glyphs.iter().enumerate() {
        let next = shaped_x.get(index + 1).copied().unwrap_or(fractional.width);
        let own = metrics
            .advance_width(skrifa::GlyphId::new(glyph.id))
            .expect("an advance");
        let kerning = next - shaped_x[index] - own;
        if pixel(kerning) != 0.0 {
            kerned_pairs += 1;
        }
        expected.push(expected[index] + pixel(own) + pixel(kerning));
    }
    assert!(kerned_pairs > 0, "the text has kerned pairs to round");
    let width = expected.pop().expect("the end of the line");
    assert_eq!(xs(&rounded, 0), expected);
    assert_eq!(rounded.width, width);
    assert_eq!(rounded.lines[0].width, width);
    assert_ne!(rounded.width, fractional.width);
    assert!((rounded.width - fractional.width).abs() < run.glyphs.len() as f32);
    assert_eq!(rounded.height, fractional.height);
    let baseline = |shaped: &ShapedText| shaped.runs[0].glyphs[0].y;
    assert_eq!(baseline(&rounded), baseline(&fractional));
}

/// The pen moves by the exact letter spacing; a glyph is drawn at the whole pixel nearest to the pen, as Chrome draws
/// glyphs without subpixel positioning.
#[test]
fn letter_spacing_adds_its_exact_amount_after_every_glyph() {
    let mut engine = TextEngine::new();
    let spacing = 0.37;
    let plain = engine.shape(KERNED, &body(TextAdvances::Pixel, 0.0), None);
    let spaced = engine.shape(KERNED, &body(TextAdvances::Pixel, spacing), None);
    let (plain_x, spaced_x) = (xs(&plain, 0), xs(&spaced, 0));
    assert_eq!(plain_x.len(), spaced_x.len());
    for (index, (plain, spaced)) in plain_x.iter().zip(&spaced_x).enumerate() {
        assert_eq!(*spaced, (plain + spacing * index as f32).round(), "glyph {index}");
    }
    let expected = plain.width + spacing * plain_x.len() as f32;
    assert!(
        (spaced.width - expected).abs() < 1e-3,
        "{} against {expected}",
        spaced.width
    );
}

#[test]
fn no_wrapped_line_is_wider_than_the_width_it_wraps_at() {
    let mut engine = TextEngine::new();
    for spacing in [0.0, 0.25] {
        let typography = body(TextAdvances::Pixel, spacing);
        let widest_word = PARAGRAPH
            .split(' ')
            .map(|word| engine.shape(word, &typography, None).width)
            .fold(0.0, f32::max);
        assert_eq!(
            engine.content_widths(PARAGRAPH, &typography, WritingDirection::Ltr).min,
            widest_word
        );
        let whole = engine.shape(PARAGRAPH, &typography, None);
        assert_eq!(
            engine.content_widths(PARAGRAPH, &typography, WritingDirection::Ltr).max,
            whole.width
        );
        let first_width = widest_word.ceil();
        let steps = ((whole.width + 20.0 - first_width) / 7.0).ceil().max(0.0) as u32;
        for step in 0..steps {
            let width = first_width + step as f32 * 7.0;
            let shaped = engine.shape(PARAGRAPH, &typography, Some(width));
            for (index, line) in shaped.lines.iter().enumerate() {
                assert!(line.width <= width + 1e-3, "line {index} is {} at {width}", line.width);
                let starts = xs(&shaped, index);
                assert_eq!(starts.first().copied(), Some(0.0), "line {index} at {width}");
                if spacing == 0.0 {
                    assert!(starts.iter().all(|x| is_whole(*x)), "line {index} at {width}");
                    assert!(is_whole(line.width));
                }
            }
            for pair in shaped.lines.windows(2) {
                let next_word = PARAGRAPH
                    .get(pair[1].text.clone())
                    .and_then(|line| line.split(' ').next())
                    .unwrap_or_default();
                let longer = PARAGRAPH
                    .get(pair[0].text.start..pair[1].text.start + next_word.len())
                    .expect("line ranges are on char boundaries");
                let longer_width = engine.shape(longer, &typography, None).width;
                assert!(longer_width > width, "{longer:?} is {longer_width}, fits in {width}");
            }
            assert_eq!(
                shaped.width,
                shaped.lines.iter().map(|line| line.width).fold(0.0, f32::max)
            );
        }
    }
}

#[test]
fn carets_stand_where_the_glyphs_do() {
    let mut engine = TextEngine::new();
    let typography = body(TextAdvances::Pixel, 0.0);
    let shaped = engine.shape(KERNED, &typography, None);
    let offsets = engine.caret_offsets(KERNED, &typography, WritingDirection::Ltr);
    assert_eq!(&offsets[..offsets.len() - 1], xs(&shaped, 0).as_slice());
    assert_eq!(offsets.last().copied(), Some(shaped.width));
    let spaced = body(TextAdvances::Pixel, 0.25);
    let offsets = engine.caret_offsets(KERNED, &spaced, WritingDirection::Ltr);
    let drawn = xs(&engine.shape(KERNED, &spaced, None), 0);
    for (offset, x) in offsets.iter().zip(&drawn) {
        assert_eq!(offset.round(), *x);
    }

    let width = 160.0;
    let wrapped = engine.shape(PARAGRAPH, &typography, Some(width));
    assert!(wrapped.lines.len() > 3);
    let places = engine.wrapped_carets(PARAGRAPH, &typography, width, TextAlign::Start, WritingDirection::Ltr);
    for run in &wrapped.runs {
        for glyph in &run.glyphs {
            let char_index = PARAGRAPH
                .get(..glyph.text as usize)
                .map_or(0, |before| before.chars().count());
            let place = places[char_index];
            assert_eq!((place.x, place.line as usize), (glyph.x, run.line), "char {char_index}");
        }
    }
}

#[test]
fn an_elided_line_fits_its_width() {
    let mut engine = TextEngine::new();
    let typography = body(TextAdvances::Pixel, 0.0);
    for width in [40.0, 75.0, 120.0] {
        let shown = engine.elide(PARAGRAPH, &typography, width, WritingDirection::Ltr);
        assert!(shown.ends_with('\u{2026}'));
        assert!(
            engine.shape(&shown, &typography, None).width <= width,
            "{shown} at {width}"
        );
    }
}

#[test]
fn hard_line_breaks_give_the_same_lines_as_fractional_advances() {
    let mut engine = TextEngine::new();
    let text = "Wave one\nToy two words\n";
    for width in [None, Some(60.0), Some(1000.0)] {
        let fractional = engine.shape(text, &body(TextAdvances::Fractional, 0.0), width);
        let rounded = engine.shape(text, &body(TextAdvances::Pixel, 0.0), width);
        let ranges = |shaped: &ShapedText| shaped.lines.iter().map(|line| line.text.clone()).collect::<Vec<_>>();
        assert_eq!(ranges(&rounded), ranges(&fractional), "{width:?}");
        assert_eq!(rounded.height, fractional.height);
    }
    let places = engine.wrapped_carets(
        text,
        &body(TextAdvances::Pixel, 0.0),
        1000.0,
        TextAlign::Start,
        WritingDirection::Ltr,
    );
    assert_eq!(places.last().map(|place| (place.x, place.line)), Some((0.0, 2)));
}

#[test]
fn a_text_set_in_the_width_it_measured_keeps_its_lines() {
    use zelazo_ir::{Node, Size};
    use zelazo_layout::{Available, Measure};
    use zelazo_text::{SharedText, TextMeasure};

    let mut theme = Theme::light();
    for style in theme.typography.values_mut() {
        style.advances = TextAdvances::Pixel;
        style.letter_spacing = 0.1;
    }
    let text = SharedText::new();
    let measure = TextMeasure::new(text.clone(), theme.clone());
    let typography = theme.typography(&Token::from("type.body")).expect("the body style");
    for content in ["Click me", "Playlist", KERNED, PARAGRAPH, "two\nlines of text"] {
        let mut node = Node::text("t", content);
        node.style.typography = Some(Token::from("type.body"));
        let unknown = Size {
            width: None,
            height: None,
        };
        let widest = Size {
            width: Available::MaxContent,
            height: Available::MaxContent,
        };
        let measured = measure.measure(&node, unknown, widest).width;
        let whole = text.with(|engine| engine.shape(content, &typography, None));
        assert!(
            measured >= whole.width && measured < whole.width + 1.0 / 64.0,
            "{content:?}"
        );
        assert_eq!((measured * 64.0).fract(), 0.0);
        let set = text.with(|engine| engine.shape(content, &typography, Some(measured)));
        assert_eq!(set.lines.len(), whole.lines.len(), "{content:?}");
    }
}

#[test]
fn a_box_snapped_to_whole_pixels_under_its_measured_width_keeps_the_lines_and_the_whole_text() {
    use zelazo_ir::{TextAlign, TextOverflow, TextPlacement};

    let typography = body(TextAdvances::Pixel, 0.1);
    let mut engine = TextEngine::new();
    for content in ["With action", "Selected", "Longer action", KERNED] {
        let whole = engine.shape(content, &typography, None);
        assert!(
            whole.width.fract() != 0.0,
            "{content:?} measures to a fraction of a pixel"
        );
        let snapped = whole.width.floor();
        for overflow in [TextOverflow::Wrap, TextOverflow::Ellipsis] {
            let placement = TextPlacement {
                overflow,
                align: TextAlign::Center,
                vertical: TextAlign::Start,
                direction: None,
            };
            let placed = engine.shape_placed(content, &typography, (snapped, whole.height, None), placement);
            assert_eq!(placed.lines.len(), 1, "{content:?} {overflow:?}");
            assert_eq!(placed.lines[0].text, whole.lines[0].text, "{content:?} {overflow:?}");
        }
    }
}

#[test]
fn a_text_that_ends_in_a_space_measures_with_it_as_with_fractional_advances() {
    let mut engine = TextEngine::new();
    for advances in [TextAdvances::Fractional, TextAdvances::Pixel] {
        let typography = body(advances, 0.0);
        let spaced = engine.shape(" as ", &typography, None);
        let bare = engine.shape(" as", &typography, None);
        assert!(
            spaced.width > bare.width + 2.0,
            "{advances:?}: {} and {}",
            spaced.width,
            bare.width
        );
        assert_eq!(
            engine.content_widths(" as ", &typography, WritingDirection::Ltr).max,
            spaced.width,
            "{advances:?}"
        );
    }
}

#[test]
fn an_invisible_character_at_the_end_of_a_line_takes_no_room() {
    let mut engine = TextEngine::new();
    let typography = body(TextAdvances::Pixel, 0.0);
    let bare = engine.shape("ab", &typography, None).width;
    for mark in ['\u{200f}', '\u{200d}', '\u{2060}', '\u{feff}'] {
        let marked = engine.shape(&format!("ab{mark}"), &typography, None).width;
        assert!((marked - bare).abs() < 0.01, "{mark:?}: {marked} instead of {bare}");
    }
}
