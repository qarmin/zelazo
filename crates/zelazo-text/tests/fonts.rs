//! Fonts beyond the bundled ones: the application's own, and the system's as a fallback in a window.

use zelazo_text::{FontError, JETBRAINS_MONO_REGULAR, MONO_FAMILY, PathCommand, ShapedText, TextEngine, glyph_path};
use zelazo_theme::{FontFamily, TextAdvances, TextHinting, Theme, Typography};

/// Noto Sans has no arrows; `JetBrains` Mono and most system fonts have.
const ARROW: &str = "Sort \u{2191}";

fn boxes(shaped: &ShapedText) -> usize {
    shaped
        .runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .filter(|glyph| glyph.id == 0)
        .count()
}

fn body() -> zelazo_theme::Typography {
    Theme::dark().typography(&"type.body".into()).expect("the body style")
}

#[test]
fn an_added_font_draws_what_the_bundled_ones_lack_and_the_rest_stays_the_same() {
    let mut engine = TextEngine::new();
    let before = engine.shape(ARROW, &body(), None);
    assert_eq!(boxes(&before), 1, "Noto Sans alone has no arrow");
    assert!(!engine.uses_system_fonts());

    assert_eq!(
        engine.add_font(JETBRAINS_MONO_REGULAR.to_vec()),
        Ok(vec![MONO_FAMILY.to_owned()])
    );
    let after = engine.shape(ARROW, &body(), None);
    assert_eq!(boxes(&after), 0);
    let first = |shaped: &ShapedText| shaped.runs.first().map(|run| run.glyphs.first().map(|g| (g.id, g.x)));
    assert_eq!(first(&after), first(&before), "\"Sort\" is still Noto Sans");

    assert_eq!(engine.add_font(b"not a font".to_vec()), Err(FontError::NoFont));
}

/// One glyph of Roboto with a weight axis from 100 to 900 (see `tests/fonts/OFL-Roboto.txt`).
const VARIABLE_ROBOTO: &[u8] = include_bytes!("fonts/Roboto-GreekExt-Variable.ttf");
const OMICRON_WITH_DASIA_AND_OXIA: &str = "\u{1f4d}";

#[test]
fn the_weight_of_a_variable_font_is_drawn_and_kept_apart_from_its_other_weights() {
    let mut engine = TextEngine::new();
    assert_eq!(engine.add_font(VARIABLE_ROBOTO.to_vec()), Ok(vec!["Roboto".to_owned()]));
    let roboto = |weight: u16| Typography {
        family: FontFamily::Named("Roboto".to_owned()),
        size: 40.0,
        weight,
        line_height: 48.0,
        letter_spacing: 0.0,
        italic: false,
        advances: TextAdvances::Fractional,
        features: Vec::new(),
        parts: Vec::new(),
    };
    // The ink of the glyph from its leftmost to its rightmost point.
    let mut drawn = |weight: u16, hinting: TextHinting| {
        let shaped = engine.shape(OMICRON_WITH_DASIA_AND_OXIA, &roboto(weight), None);
        let run = shaped.runs.first().expect("the glyph is in the font");
        assert_ne!(run.glyphs[0].id, 0);
        let path = glyph_path(&run.face, run.glyphs[0].id, run.font_size, hinting).expect("an outline");
        let across = path.commands.iter().filter_map(|command| match *command {
            PathCommand::MoveTo(x, _)
            | PathCommand::LineTo(x, _)
            | PathCommand::QuadTo(_, _, x, _)
            | PathCommand::CurveTo(_, _, _, _, x, _) => Some(x),
            PathCommand::Close => None,
        });
        let (left, right) = across.fold((f32::MAX, f32::MIN), |(left, right), x| (left.min(x), right.max(x)));
        (run.face.clone(), right - left, shaped.width)
    };
    for hinting in [TextHinting::Off, TextHinting::Smooth] {
        let (regular, regular_ink, regular_advance) = drawn(400, hinting);
        let (black, black_ink, black_advance) = drawn(900, hinting);
        let (thin, thin_ink, _) = drawn(100, hinting);
        assert!(
            regular.coords().iter().all(|coord| *coord == 0),
            "400 is where the file stands"
        );
        assert!(black.coords().iter().any(|coord| *coord > 0));
        assert!(thin.coords().iter().any(|coord| *coord < 0));
        assert!(
            regular.id != black.id && regular.id != thin.id && thin.id != black.id,
            "glyph caches keep by the face id, so each weight has its own"
        );
        assert!(
            thin_ink < regular_ink && regular_ink < black_ink,
            "{hinting:?}: {thin_ink} {regular_ink} {black_ink}"
        );
        assert!(
            regular_advance < black_advance,
            "layout and drawing agree on the weight"
        );
    }
}

#[cfg(feature = "system-fonts")]
#[test]
fn the_system_fonts_fill_in_where_a_system_font_has_the_character() {
    let mut engine = TextEngine::with_system_fonts();
    assert!(engine.uses_system_fonts());
    let mut bundled = TextEngine::new();
    if engine.family_names().len() <= bundled.family_names().len() {
        return; // no fontconfig or no fonts on this machine: nothing to fall back to
    }
    let shaped = engine.shape(ARROW, &body(), None);
    assert_eq!(boxes(&shaped), 0, "some system font has an arrow");
    let plain = "Plain text";
    assert_eq!(
        engine
            .shape(plain, &body(), None)
            .runs
            .iter()
            .map(|r| r.glyphs.len())
            .sum::<usize>(),
        bundled
            .shape(plain, &body(), None)
            .runs
            .iter()
            .map(|r| r.glyphs.len())
            .sum::<usize>(),
    );
    assert_eq!(
        engine.shape(plain, &body(), None).width,
        bundled.shape(plain, &body(), None).width,
        "text the bundled fonts have is shaped by them"
    );
}

/// `font` with the space between lines its tables ask for set to `gap`, its family named with other letters.
fn with_line_gap(font: &[u8], gap: i16, family: (&str, &str)) -> Vec<u8> {
    let mut font = font.to_vec();
    let number = |font: &[u8], at: usize, bytes: usize| {
        let part = font.get(at..at + bytes).expect("inside the font");
        part.iter().fold(0_usize, |sum, byte| (sum << 8) | usize::from(*byte))
    };
    let tables = number(&font, 4, 2);
    // `hhea` and `OS/2`, each with where its gap is.
    for (name, field) in [(b"hhea", 8), (b"OS/2", 72)] {
        let record = (0..tables).map(|index| 12 + 16 * index);
        let record = record
            .into_iter()
            .find(|at| font.get(*at..at + 4) == Some(name))
            .expect("the table");
        let at = number(&font, record + 8, 4) + field;
        font.get_mut(at..at + 2)
            .expect("the field")
            .copy_from_slice(&gap.to_be_bytes());
    }
    let wide = |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let (old, new) = (wide(family.0), wide(family.1));
    assert_eq!(old.len(), new.len(), "the table keeps its places");
    for at in 0..font.len() - old.len() {
        if font.get(at..at + old.len()) == Some(&old) {
            font.get_mut(at..at + old.len())
                .expect("the name")
                .copy_from_slice(&new);
        }
    }
    font
}

#[test]
fn the_space_a_font_asks_for_between_lines_moves_no_line_in_its_box() {
    let mut engine = TextEngine::new();
    let gapped = with_line_gap(JETBRAINS_MONO_REGULAR, 700, (MONO_FAMILY, "JetBrains Gaps"));
    assert_eq!(engine.add_font(gapped), Ok(vec!["JetBrains Gaps".to_owned()]));
    let typography = |family: FontFamily| Typography { family, ..body() };
    let mut line = |family: FontFamily| {
        let shaped = engine.shape("Hxg\nHxg", &typography(family), None);
        let baselines: Vec<_> = shaped
            .runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .map(|glyph| glyph.y)
            .collect();
        (shaped.height, baselines)
    };
    assert_eq!(
        line(FontFamily::Named("JetBrains Gaps".to_owned())),
        line(FontFamily::Mono)
    );
}

#[test]
fn a_caret_stands_between_the_letters_of_a_ligature() {
    let mut engine = TextEngine::new();
    let ligature = ["ffi", "fi", "fl", "ff"].into_iter().find(|text| {
        let shaped = engine.shape(text, &body(), None);
        shaped.runs.iter().map(|run| run.glyphs.len()).sum::<usize>() < text.len()
    });
    let text = ligature.expect("Noto Sans has one");
    let offsets = engine.caret_offsets(text, &body(), zelazo_ir::WritingDirection::Ltr);
    assert_eq!(offsets.len(), text.len() + 1);
    assert!(
        offsets
            .windows(2)
            .all(|pair| matches!(pair, [left, right] if left + 1.0 < *right)),
        "{text}: {offsets:?}"
    );
}
