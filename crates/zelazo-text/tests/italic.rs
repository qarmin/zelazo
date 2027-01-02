use zelazo_text::{GlyphRun, PathCommand, TextEngine, glyph_path};
use zelazo_theme::{FontFamily, TextAdvances, TextHinting, Typography};

/// One glyph of Roboto with a weight axis and no italic face or axis (see `tests/fonts/OFL-Roboto.txt`).
const VARIABLE_ROBOTO: &[u8] = include_bytes!("fonts/Roboto-GreekExt-Variable.ttf");
const OMICRON_WITH_DASIA_AND_OXIA: &str = "\u{1f4d}";

fn style((family, weight): (FontFamily, u16), italic: bool, advances: TextAdvances) -> Typography {
    Typography {
        family,
        size: 40.0,
        weight,
        line_height: 48.0,
        letter_spacing: 0.0,
        italic,
        advances,
        features: Vec::new(),
        parts: Vec::new(),
    }
}

fn points(run: &GlyphRun, hinting: TextHinting) -> Vec<(f32, f32)> {
    let glyph = run.glyphs.first().expect("a glyph");
    let path = glyph_path(&run.face, glyph.id, run.font_size, hinting).expect("an outline");
    path.commands
        .iter()
        .flat_map(|command| match *command {
            PathCommand::MoveTo(x, y) | PathCommand::LineTo(x, y) => vec![(x, y)],
            PathCommand::QuadTo(cx, cy, x, y) => vec![(cx, cy), (x, y)],
            PathCommand::CurveTo(c1x, c1y, c2x, c2y, x, y) => vec![(c1x, c1y), (c2x, c2y), (x, y)],
            PathCommand::Close => Vec::new(),
        })
        .collect()
}

#[test]
fn a_font_without_an_italic_face_is_slanted_like_chromes_fake_italic_and_kept_apart_from_its_upright_face() {
    let mut engine = TextEngine::new();
    engine.add_font(VARIABLE_ROBOTO.to_vec()).expect("Roboto");
    let fourteen_degrees = 14f32.to_radians().tan();
    let roboto = || FontFamily::Named("Roboto".to_owned());
    for (font, text) in [
        ((FontFamily::Sans, 400), "H"),
        ((roboto(), 400), OMICRON_WITH_DASIA_AND_OXIA),
        ((roboto(), 700), OMICRON_WITH_DASIA_AND_OXIA),
    ] {
        for advances in [TextAdvances::Fractional, TextAdvances::Pixel] {
            let upright = engine.shape(text, &style(font.clone(), false, advances), None);
            let italic = engine.shape(text, &style(font.clone(), true, advances), None);
            let (upright_run, italic_run) = (&upright.runs[0], &italic.runs[0]);
            assert_eq!(upright_run.face.slant(), 0.0);
            assert!(
                (italic_run.face.slant() - fourteen_degrees).abs() < 1e-6,
                "{font:?} {advances:?}"
            );
            assert_ne!(
                upright_run.face.id, italic_run.face.id,
                "glyph caches keep by the face id"
            );
            assert_eq!(upright_run.glyphs, italic_run.glyphs, "a slant moves no glyph");
            assert_eq!(upright.width.to_bits(), italic.width.to_bits());
            for hinting in [TextHinting::Off, TextHinting::Smooth] {
                let (straight, slanted) = (points(upright_run, hinting), points(italic_run, hinting));
                assert_eq!(straight.len(), slanted.len());
                assert!(
                    straight.iter().any(|(_, y)| *y < -10.0),
                    "the glyph stands above its baseline"
                );
                for ((x, y), (slanted_x, slanted_y)) in straight.iter().zip(&slanted) {
                    assert_eq!(y, slanted_y);
                    assert!(
                        (x - y * fourteen_degrees - slanted_x).abs() < 1e-3,
                        "{x},{y} -> {slanted_x}"
                    );
                }
            }
        }
    }
}
