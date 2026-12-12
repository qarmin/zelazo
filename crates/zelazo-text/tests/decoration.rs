use zelazo_ir::{TextAlign, TextDecoration, TextOverflow, TextPlacement};
use zelazo_text::{DecorationLine, TextEngine, decoration_bars};
use zelazo_theme::{FontFamily, TextAdvances, Typography};

fn noto(advances: TextAdvances) -> Typography {
    Typography {
        family: FontFamily::Sans,
        size: 40.0,
        weight: 400,
        line_height: 48.0,
        letter_spacing: 0.0,
        italic: false,
        advances,
    }
}

#[test]
fn every_line_is_decorated_across_its_width_at_the_fonts_positions_on_whole_pixels() {
    let mut engine = TextEngine::new();
    let both = TextDecoration {
        underline: true,
        line_through: true,
    };
    let placement = TextPlacement {
        align: TextAlign::Center,
        vertical: TextAlign::Center,
        overflow: TextOverflow::Wrap,
        direction: None,
    };
    let (x, y) = (10.25, 20.5);
    for advances in [TextAdvances::Fractional, TextAdvances::Pixel] {
        let shaped = engine.shape_placed("Hello wide world", &noto(advances), (230.0, 140.0, None), placement);
        assert_eq!(shaped.lines.len(), 2, "{advances:?}");
        let bars = decoration_bars(&shaped, (x, y), both);
        assert_eq!(bars.len(), 4);
        for (index, line) in shaped.lines.iter().enumerate() {
            let first_glyph = shaped
                .runs
                .iter()
                .filter(|run| run.line == index)
                .flat_map(|run| &run.glyphs)
                .map(|glyph| glyph.x)
                .fold(f32::MAX, f32::min);
            assert!(line.x > 10.0, "a centered line starts inside the box: {}", line.x);
            assert!((line.x - first_glyph).abs() < 0.01, "{} {first_glyph}", line.x);
            let baseline = (y + line.baseline).round();
            let glyph_baseline = shaped.runs.iter().find(|run| run.line == index).expect("a run").glyphs[0].y;
            assert_eq!(line.baseline, glyph_baseline, "the line moves down with its glyphs");
            let [under, through] = [bars[2 * index], bars[2 * index + 1]];
            // Noto Sans at 40 px: the underline 4 px below the baseline and 2 px thick, the line-through two thirds of
            // the 42.76 px ascent down from the top of the text, less half its thickness.
            assert_eq!(
                (under.line, under.y, under.height),
                (DecorationLine::Underline, baseline + 4.0, 2.0)
            );
            assert_eq!(
                (through.line, through.y, through.height),
                (DecorationLine::LineThrough, baseline - 15.0, 2.0)
            );
            for bar in [under, through] {
                assert_eq!(bar.x, (x + line.x).round());
                assert_eq!(bar.x + bar.width, (x + line.x + line.width).round());
            }
        }
        assert!(decoration_bars(&shaped, (x, y), TextDecoration::NONE).is_empty());
        let only_under = decoration_bars(&shaped, (x, y), TextDecoration::UNDERLINE);
        assert!(only_under.len() == 2 && only_under.iter().all(|bar| bar.line == DecorationLine::Underline));
    }
}

#[test]
fn a_thin_decoration_is_a_pixel_thick() {
    let small = Typography {
        size: 9.0,
        line_height: 12.0,
        ..noto(TextAdvances::Fractional)
    };
    let shaped = TextEngine::new().shape("Hello", &small, None);
    let bars = decoration_bars(&shaped, (0.0, 0.0), TextDecoration::UNDERLINE);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].height, 1.0, "0.45 px of the font is a pixel");
    assert_eq!(bars[0].y, shaped.lines[0].baseline.round() + 1.0);
}

/// One glyph of Roboto (see `tests/fonts/OFL-Roboto.txt`).
const VARIABLE_ROBOTO: &[u8] = include_bytes!("fonts/Roboto-GreekExt-Variable.ttf");

#[test]
fn roboto_at_16_px_is_decorated_where_chrome_decorates_it() {
    let mut engine = TextEngine::new();
    engine.add_font(VARIABLE_ROBOTO.to_vec()).expect("Roboto");
    let roboto = Typography {
        family: FontFamily::Named("Roboto".to_owned()),
        size: 16.0,
        line_height: 24.0,
        ..noto(TextAdvances::Pixel)
    };
    let shaped = engine.shape("\u{1f4d}", &roboto, None);
    let both = TextDecoration {
        underline: true,
        line_through: true,
    };
    let bars = decoration_bars(&shaped, (0.0, 0.0), both);
    let baseline = shaped.lines[0].baseline.round();
    // Chrome on Linux (checkbox and date picker stories of a component library): a 1 px underline a row under the baseline and a
    // 1 px line-through 6 rows over it, where the OS/2 strikeout (512 of 2048 units) would put it 4 rows over.
    let rows: Vec<(f32, f32)> = bars.iter().map(|bar| (bar.y - baseline, bar.height)).collect();
    assert_eq!(rows, [(1.0, 1.0), (-6.0, 1.0)]);
}
