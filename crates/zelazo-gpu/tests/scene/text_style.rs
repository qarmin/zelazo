use zelazo_ir::TextDecoration;
use zelazo_layout::Rect;
use zelazo_scene::Op;
use zelazo_theme::{Color, TextRaster, Typography};

use crate::fixture::{bench, body, list};

fn line(y: f32, text: &str, typography: Typography) -> Op {
    decorated(y, text, typography, TextDecoration::NONE)
}

fn decorated(y: f32, text: &str, typography: Typography, decoration: TextDecoration) -> Op {
    Op::Text {
        ink: None,
        wrap: None,
        raster: TextRaster::default(),
        placement: zelazo_ir::TextPlacement::default(),
        rect: Rect::new(12.0, y, 200.0, typography.line_height),
        text: text.to_owned(),
        typography,
        color: Color::rgb(236, 238, 242),
        spans: Vec::new(),
        decoration,
    }
}

#[test]
fn italic_text_matches_the_reference() {
    let Some(mut bench) = bench() else { return };
    let italic = Typography { italic: true, ..body() };
    let large = Typography {
        size: 36.0,
        line_height: 44.0,
        ..italic.clone()
    };
    let scene = list([
        (None, line(10.0, "Zażółć gęślą jaźń", italic.clone())),
        (None, line(40.5, "The quick brown fox", italic)),
        (None, line(70.0, "Hf jaźń", large)),
    ]);
    let (result, stats) = bench.against_reference(&scene, 2);
    assert!(result.differing == 0 && result.max_delta <= 2, "{result:?}");
    assert!(stats.glyphs > 30, "{stats:?}");
}

#[test]
fn decorated_text_matches_the_reference_and_its_lines_are_drawn() {
    let Some(mut bench) = bench() else { return };
    let both = TextDecoration {
        underline: true,
        line_through: true,
        ..TextDecoration::NONE
    };
    let large = Typography {
        size: 30.0,
        line_height: 36.0,
        ..body()
    };
    let italic = Typography { italic: true, ..body() };
    let text = |decoration| {
        list([
            (
                None,
                decorated(10.0, "Underlined words", body(), TextDecoration::UNDERLINE),
            ),
            (None, decorated(40.5, "Struck through", italic.clone(), decoration)),
            (None, decorated(70.0, "Both lines", large.clone(), both)),
        ])
    };
    let scene = text(TextDecoration::LINE_THROUGH);
    let (result, stats) = bench.against_reference(&scene, 1);
    assert!(result.differing == 0 && result.max_delta <= 1, "{result:?}");
    let (with_lines, _) = bench.draw(&scene);
    let (without, _) = bench.draw(&text(TextDecoration::NONE));
    assert_ne!(with_lines, without, "the line-through is drawn on the GPU");
    assert!(stats.glyphs > 30, "{stats:?}");
}
