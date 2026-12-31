use zelazo_ir::{TextDecoration, TextSpan};
use zelazo_layout::Rect;
use zelazo_scene::{Op, SpanPaint};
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

#[test]
fn a_text_with_faces_boxes_and_lines_of_its_parts_matches_the_reference() {
    let Some(mut bench) = bench() else { return };
    let theme = zelazo_theme::Theme::dark();
    let mut typography = body();
    let spans = [
        TextSpan::new(4..8).typography("type.strong"),
        TextSpan::new(13..17).typography("type.mono"),
        TextSpan::new(18..23).typography("type.heading"),
    ];
    theme.set_parts(&mut typography, &spans, |unknown| panic!("{unknown:?}"));
    let text = |marked: bool| {
        let mut op = decorated(
            10.5,
            "Some bold and code large",
            typography.clone(),
            TextDecoration::NONE,
        );
        if let Op::Text { spans, rect, .. } = &mut op {
            rect.height = 80.0;
            let mark = |start, end| SpanPaint {
                start,
                end,
                ..SpanPaint::default()
            };
            spans.push(SpanPaint {
                fill: marked.then_some(Color::rgb(60, 70, 90)),
                ..mark(13, 17)
            });
            spans.push(SpanPaint {
                color: Some(Color::rgb(240, 160, 60)),
                underline: marked,
                line_through: marked,
                ..mark(4, 23)
            });
        }
        list([(None, op)])
    };
    let (result, stats) = bench.against_reference(&text(true), 2);
    // The corners of the box are antialiased by a distance here and by an area there.
    assert!(result.percent() < 0.1 && result.max_delta <= 24, "{result:?}");
    assert!(stats.glyphs > 15, "{stats:?}");
    let ((marked, _), (plain, _)) = (bench.draw(&text(true)), bench.draw(&text(false)));
    assert_ne!(marked, plain, "the box and the lines are drawn on the GPU");
}
