//! Texts with glyphs in color, for both GPU renderers.

use zelazo_ir::{NodeKey, TextDecoration, TextPlacement};
use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, Op, Part, SpanPaint};
use zelazo_text::SharedText;
use zelazo_theme::{Color, TextRaster, Theme, Typography};

const EMOJI: &[u8] = include_bytes!("../../../zelazo-text/tests/fonts/NotoColorEmoji-Partial.ttf");
const LAYERS: &[u8] = include_bytes!("../../../zelazo-text/tests/fonts/TestGlyphs-Colr1.ttf");
/// Digits and signs as bitmaps.
const BITMAPS: &str = "Noto Color Emoji";
/// Gradients, and shapes in the color of the text.
const SHAPES: &str = "\u{f0100} \u{f1000} ab \u{f0b02}";

pub(crate) fn add_fonts(text: &SharedText) {
    for font in [EMOJI, LAYERS] {
        text.with(|engine| engine.add_font(font.to_vec())).expect("a font");
    }
}

pub(crate) fn texts() -> DisplayList {
    let body = Theme::dark().typography(&"type.body".into()).expect("the body style");
    let bitmaps = Typography {
        family: BITMAPS.to_owned().into(),
        ..body.clone()
    };
    let large = |size: f32, typography: &Typography| Typography {
        size,
        line_height: size,
        ..typography.clone()
    };
    let (red, faint) = (Color::rgb(230, 60, 60), Color::rgba(90, 200, 120, 110));
    let blue = SpanPaint {
        start: 0,
        end: 9,
        color: Some(Color::rgb(80, 120, 255)),
        ..SpanPaint::default()
    };
    let clip = Rect::new(0.0, 0.0, 200.5, 150.0);
    [
        ((4.0, 2.0), "12\u{a9} 34", bitmaps.clone(), red, vec![], None),
        ((4.6, 22.4), SHAPES, body.clone(), red, vec![], None),
        ((120.3, 22.0), SHAPES, body.clone(), faint, vec![blue], None),
        ((120.0, 2.0), "5\u{ae}\u{a9}", bitmaps.clone(), faint, vec![], None),
        ((2.0, 44.0), "8\u{ae}", large(50.0, &bitmaps), red, vec![], None),
        // Past what the atlas takes, cut by a clip and by the window.
        (
            (-30.0, 40.0),
            "\u{ae}",
            large(330.0, &bitmaps),
            faint,
            vec![],
            Some(clip),
        ),
        ((130.0, 60.0), "\u{f1000}", large(560.0, &body), red, vec![], None),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, ((x, y), text, typography, color, spans, clip))| {
        let op = Op::Text {
            ink: None,
            wrap: None,
            raster: TextRaster::default(),
            placement: TextPlacement::default(),
            rect: Rect::new(x, y, 1000.0, typography.line_height),
            text: text.to_owned(),
            typography,
            color,
            spans,
            decoration: TextDecoration::NONE,
        };
        Command::new(NodeKey::new(format!("n{index}")), Part::Content, clip, op)
    })
    .collect()
}
