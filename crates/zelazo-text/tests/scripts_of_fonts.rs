//! Scripts the bundled fonts lack, set with small cuts of the Noto fonts: whose shapes Han characters take, the
//! punctuation between Latin and Han, particles of Hangul after Latin, conjuncts and reordered vowels, marks over Thai and
//! Lao letters.

use zelazo_text::{GlyphPath, HanVariant, ShapedText, TextEngine, glyph_path};
use zelazo_theme::{FontFamily, TextAdvances, TextHinting, Typography};

/// Five families in one file, for Japanese, Korean, Simplified and Traditional Chinese and Hong Kong, without `locl`.
const REGIONS: &[u8] = include_bytes!("fonts/NotoSansCJK-Partial.ttc");
/// The Japanese family alone, with the other shapes behind `locl`.
const EVERY_SHAPE: &[u8] = include_bytes!("fonts/NotoSansCJKjp-Partial.otf");
const DEVANAGARI: &[u8] = include_bytes!("fonts/NotoSansDevanagari-Partial.ttf");
const HANGUL: &[u8] = include_bytes!("fonts/NotoSansCJKkr-Partial.otf");
const THAI: &[u8] = include_bytes!("fonts/NotoSansThai-Partial.ttf");
const LAO: &[u8] = include_bytes!("fonts/NotoSansLao-Partial.ttf");

/// "Straight", with a stroke more or less by language.
const STRAIGHT: &str = "\u{76f4}";
const FULL_STOP: &str = "\u{3002}";
const SIZE: f32 = 1000.0;

fn body() -> Typography {
    Typography {
        family: FontFamily::Sans,
        size: SIZE,
        weight: 400,
        line_height: 1400.0,
        letter_spacing: 0.0,
        italic: false,
        advances: TextAdvances::Fractional,
        features: Vec::new(),
        parts: Vec::new(),
    }
}

fn outlines(shaped: &ShapedText) -> Vec<GlyphPath> {
    shaped
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(move |glyph| (run, glyph.id)))
        .map(|(run, id)| {
            assert_ne!(id, 0, "a font has the glyph");
            glyph_path(&run.face, id, run.font_size, TextHinting::Off).expect("an outline")
        })
        .collect()
}

fn drawn(engine: &mut TextEngine, language: Option<&str>, text: &str) -> Vec<GlyphPath> {
    engine.set_language(language);
    outlines(&engine.shape(text, &body(), None))
}

fn with_font(data: &[u8]) -> TextEngine {
    let mut engine = TextEngine::new();
    engine.add_font(data.to_vec()).expect("a font");
    engine
}

#[test]
fn han_characters_take_the_shapes_of_the_language() {
    for font in [REGIONS, EVERY_SHAPE] {
        let mut engine = with_font(font);
        let as_registered = drawn(&mut engine, None, STRAIGHT);
        let japanese = drawn(&mut engine, Some("ja"), STRAIGHT);
        let korean = drawn(&mut engine, Some("ko"), STRAIGHT);
        let simplified = drawn(&mut engine, Some("zh-CN"), STRAIGHT);
        let traditional = drawn(&mut engine, Some("zh-TW"), STRAIGHT);
        let hong_kong = drawn(&mut engine, Some("zh-Hant-HK"), STRAIGHT);
        assert_eq!(as_registered, japanese, "the first family of the file");
        assert_eq!(korean, japanese);
        assert_eq!(traditional, simplified);
        assert_ne!(simplified, japanese);
        assert_ne!(hong_kong, simplified);
        assert_ne!(hong_kong, japanese);

        // In Taiwan the full stop stands in the middle of its square, not in the corner.
        let corner = drawn(&mut engine, Some("zh-CN"), FULL_STOP);
        assert_ne!(drawn(&mut engine, Some("zh-TW"), FULL_STOP), corner);
        assert_eq!(drawn(&mut engine, Some("ja"), FULL_STOP), corner);

        assert_eq!(drawn(&mut engine, Some("pl"), STRAIGHT), as_registered);
    }
}

#[test]
fn the_families_of_a_file_are_tried_in_its_order() {
    let in_the_file = ["JP", "KR", "SC", "TC", "HK"].map(|region| format!("Noto Sans CJK {region}"));
    for _ in 0..20 {
        assert_eq!(TextEngine::new().add_font(REGIONS.to_vec()), Ok(in_the_file.to_vec()));
    }
}

#[test]
fn another_language_drops_what_was_shaped_only_when_the_shapes_change() {
    let mut engine = with_font(REGIONS);
    let revision = engine.fonts_revision();
    assert!(!engine.set_language(Some("pl")));
    assert_eq!(engine.fonts_revision(), revision);
    assert!(engine.set_language(Some("zh-TW")));
    assert_eq!(engine.han_variant(), Some(HanVariant::Traditional));
    assert!(!engine.set_language(Some("zh-Hant")));
    assert_ne!(engine.fonts_revision(), revision);
    assert!(engine.set_language(None));
}

#[test]
fn latin_letters_beside_han_keep_their_font_and_place() {
    let mut engine = with_font(REGIONS);
    engine.set_language(Some("ja"));
    let alone = engine.shape("OK", &body(), None);
    let mixed = engine.shape("OK\u{3002}\u{76f4}OK", &body(), None);
    let ids = |shaped: &ShapedText| -> Vec<(usize, u32, f32)> {
        let runs = shaped.runs.iter().enumerate();
        runs.flat_map(|(run, glyphs)| glyphs.glyphs.iter().map(move |glyph| (run, glyph.id, glyph.x)))
            .collect()
    };
    let (latin, all) = (ids(&alone), ids(&mixed));
    assert_eq!(all.len(), 6);
    assert_eq!(all[..2], latin[..]);
    // The two full-width glyphs are a whole em each.
    let places: Vec<f32> = all.iter().map(|&(_, _, x)| x).collect();
    assert_eq!(
        places[2..5],
        [alone.width, alone.width + SIZE, alone.width + 2.0 * SIZE]
    );
    let faces: Vec<_> = mixed.runs.iter().map(|run| run.face.clone()).collect();
    assert_eq!(faces.first(), faces.last(), "Latin after Han is the bundled font again");
    assert!(faces.len() > 1);
}

/// Glyph and place of everything in a line, the place from its left end and baseline.
fn places(shaped: &ShapedText) -> Vec<(u32, f32, f32)> {
    let baseline = shaped
        .runs
        .first()
        .and_then(|run| run.glyphs.first())
        .map_or(0.0, |glyph| glyph.y);
    let glyphs = shaped.runs.iter().flat_map(|run| &run.glyphs);
    glyphs
        .map(|glyph| (glyph.id, glyph.x.round(), (glyph.y - baseline).round()))
        .collect()
}

/// A text in a script of `font`, and its glyphs with their places as `HarfBuzz` 15.0.0 sets them.
type Set = (&'static str, &'static [(u32, f32, f32)]);

/// `text` beside Latin letters stands as it does alone, in one font, with the Latin letters in theirs.
fn stands_beside_latin(font: &[u8], sets: &[Set]) {
    let mut engine = with_font(font);
    let latin = engine.shape("OK", &body(), None);
    for (text, glyphs) in sets {
        let alone = engine.shape(text, &body(), None);
        assert_eq!(places(&alone), *glyphs, "{text:?}");
        assert!(engine.can_draw(text), "{text:?}");
        let mixed = engine.shape(&format!("OK{text}OK"), &body(), None);
        let moved = |by: f32| move |&(id, x, y): &(u32, f32, f32)| (id, (x + by).round(), y);
        let mut expected = places(&latin);
        let end = latin.width + alone.width;
        expected.extend(places(&alone).iter().map(moved(latin.width)));
        expected.extend(places(&latin).iter().map(moved(end)));
        let found = places(&mixed);
        assert_eq!(found.len(), expected.len(), "{text:?}");
        for (found, expected) in found.iter().zip(&expected) {
            assert_eq!((found.0, found.2), (expected.0, expected.2), "{text:?}");
            assert!((found.1 - expected.1).abs() <= 1.0, "{text:?}: {found:?} {expected:?}");
        }
        let [before, script, after] = mixed.runs.as_slice() else {
            panic!("{text:?} is taken apart into {} runs", mixed.runs.len());
        };
        assert_eq!(before.face, after.face);
        assert_ne!(before.face, script.face);
    }
}

/// A file name from a Mac has its syllables taken apart into letters; they are the same glyph.
#[test]
fn a_particle_of_hangul_after_latin_is_one_syllable_however_it_is_written() {
    stands_beside_latin(
        HANGUL,
        &[
            ("\u{c740}", &[(6, 0.0, 0.0)]),
            ("\u{110b}\u{1173}\u{11ab}", &[(6, 0.0, 0.0)]),
            ("\u{ac00}\u{c740}", &[(5, 0.0, 0.0), (6, 920.0, 0.0)]),
        ],
    );
}

#[test]
fn marks_over_thai_and_lao_letters_stand_as_harfbuzz_sets_them() {
    stands_beside_latin(
        THAI,
        &[
            // A vowel over the letter and a tone over the vowel.
            (
                "\u{e17}\u{e35}\u{e48}",
                &[(21, 0.0, 0.0), (15, 606.0, 0.0), (5, 606.0, 0.0)],
            ),
            // The ring of the vowel am goes under the tone, and its other half after the letter.
            (
                "\u{e19}\u{e49}\u{e33}",
                &[(11, 0.0, 0.0), (9, 613.0, 0.0), (8, 584.0, 0.0), (13, 613.0, 0.0)],
            ),
            // A vowel under the letter.
            (
                "\u{e1b}\u{e39}\u{e48}",
                &[(12, 0.0, 0.0), (19, 591.0, 0.0), (4, 606.0, 0.0)],
            ),
        ],
    );
    stands_beside_latin(
        LAO,
        &[
            (
                "\u{e97}\u{eb5}\u{ec8}",
                &[(1, 0.0, 0.0), (4, 144.0, 0.0), (11, 450.0, 0.0)],
            ),
            (
                "\u{e99}\u{ec9}\u{eb3}",
                &[(2, 0.0, 0.0), (18, 280.0, 0.0), (3, 614.0, 0.0)],
            ),
        ],
    );
}

/// The glyphs and advances are those of `HarfBuzz` 15.0.0 on the same file, whose em is 1000 units.
#[test]
fn conjuncts_and_reordered_vowels_are_set_as_harfbuzz_sets_them() {
    let mut engine = with_font(DEVANAGARI);
    let set = |engine: &mut TextEngine, text: &str| -> Vec<(u32, f32)> {
        let shaped = engine.shape(text, &body(), None);
        let glyphs = shaped.runs.iter().flat_map(|run| &run.glyphs);
        glyphs.map(|glyph| (glyph.id, glyph.x.round())).collect()
    };
    // Ka, virama and ssa become one letter, and the vowel i written after them stands before it.
    assert_eq!(
        set(&mut engine, "\u{915}\u{94d}\u{937}\u{93f}"),
        [(27, 0.0), (7, 259.0)]
    );
    // Ra and virama before ma become a mark over the vowel that follows.
    assert_eq!(
        set(&mut engine, "\u{930}\u{94d}\u{92e}\u{940}"),
        [(4, 0.0), (41, 598.0)]
    );
}

#[test]
fn what_can_be_drawn_is_told_of_the_letters_and_not_of_what_has_no_glyph() {
    let mut engine = with_font(DEVANAGARI);
    for text in [
        "",
        "abc",
        "two\nlines",
        "a\tb",
        "soft\u{ad}hyphen",
        "\u{915}\u{94d}\u{937}",
    ] {
        assert!(engine.can_draw(text), "{text:?}");
    }
    assert!(!engine.can_draw("\u{76f4}"));
    assert!(!engine.can_draw("two\n\u{76f4}"));
}
