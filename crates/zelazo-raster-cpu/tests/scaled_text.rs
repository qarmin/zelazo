//! A text painted on a display with more pixels breaks and is cut where layout measured it.

use zelazo_ir::{TextDecoration, TextOverflow, TextPlacement, WritingDirection};
use zelazo_layout::Rect;
use zelazo_scene::Op;
use zelazo_text::SharedText;
use zelazo_theme::{Color, TextAdvances, TextRaster, Theme, Typography};

const SCALES: [f32; 6] = [1.1, 1.25, 1.5, 1.75, 2.0, 2.625];

/// The text `scale` times larger in the box layout gives it, as it is painted.
fn painted(
    text: &SharedText,
    content: &str,
    typography: &Typography,
    overflow: TextOverflow,
    scale: f32,
) -> (String, Vec<f32>) {
    let (width, height) =
        text.with(|engine| engine.measure(content, typography, None, overflow, WritingDirection::Ltr));
    let op = Op::Text {
        ink: None,
        rect: Rect::new(3.0, 5.0, width.ceil(), height.ceil()),
        wrap: None,
        text: content.to_owned(),
        typography: typography.clone(),
        placement: TextPlacement {
            overflow,
            ..TextPlacement::default()
        },
        color: Color::rgb(230, 230, 230),
        spans: Vec::new(),
        raster: TextRaster::PLAIN,
        decoration: TextDecoration::NONE,
    };
    let Op::Text {
        rect,
        wrap,
        typography,
        placement,
        ..
    } = op.scaled(scale)
    else {
        panic!("a text")
    };
    let shaped =
        text.with(|engine| engine.shape_placed(content, &typography, (rect.width, rect.height, wrap), placement));
    let glyphs = shaped
        .runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .map(|glyph| glyph.x / scale);
    (
        format!("{} lines, {:?} hidden", shaped.lines.len(), shaped.hidden),
        glyphs.collect(),
    )
}

#[test]
fn a_line_as_wide_as_its_box_stays_whole_at_every_scale() {
    let text = SharedText::new();
    let words = (0..200).map(|number| format!("Row {number} of <b>&amp;</b>a"));
    let long = (1..12).map(|times| "A long line of small words ".repeat(times * 2) + "end");
    // 196 px to the last digit, and 343.00006 px at 1.75.
    let texts: Vec<String> = words
        .chain(long)
        .chain(["żółw ŹDŹBŁO <b>&amp;</b>a".to_owned()])
        .collect();
    let body = Theme::dark().typography(&"type.body".into()).expect("a body style");
    for (content, advances) in texts
        .iter()
        .flat_map(|content| [TextAdvances::Fractional, TextAdvances::Pixel].map(|advances| (content, advances)))
    {
        let typography = Typography {
            advances,
            ..body.clone()
        };
        for overflow in [TextOverflow::Wrap, TextOverflow::Ellipsis] {
            let (whole, stand) = painted(&text, content, &typography, overflow, 1.0);
            for scale in SCALES {
                let (larger, at) = painted(&text, content, &typography, overflow, scale);
                assert_eq!(larger, whole, "{content:?} {advances:?} {overflow:?} at {scale}");
                // Where the caret goes, but for the pixel of the display a glyph may be rounded to.
                let off = stand.iter().zip(&at).map(|(one, other)| (one - other).abs());
                let furthest = off.fold(0.0, f32::max);
                assert!(
                    furthest <= 0.51,
                    "{content:?} {advances:?} at {scale}: a glyph is {furthest} px off"
                );
            }
        }
    }
}
