use zelazo_ir::{NodeKey, TextDecoration, TextPlacement};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame};
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Part};
use zelazo_text::{SharedText, TextEngine};
use zelazo_theme::{Color, TextAdvances, TextPosition, TextRaster, Theme, Typography};

const BACKGROUND: Color = Color::rgb(20, 22, 26);
const BG: [u8; 4] = [20, 22, 26, 255];
const SIZE: (u32, u32) = (160, 56);

fn body(italic: bool) -> Typography {
    Typography {
        italic,
        ..Theme::dark().typography.get("body").cloned().expect("body style")
    }
}

fn text_op(rect: Rect, text: &str, typography: Typography) -> Op {
    decorated(rect, text, typography, TextDecoration::NONE)
}

fn decorated(rect: Rect, text: &str, typography: Typography, decoration: TextDecoration) -> Op {
    Op::Text {
        ink: None,
        wrap: None,
        raster: TextRaster::PLAIN,
        placement: TextPlacement::default(),
        rect,
        text: text.to_owned(),
        typography,
        color: Color::rgb(255, 255, 255),
        spans: Vec::new(),
        decoration,
    }
}

fn render(op: Op) -> Frame {
    let list = DisplayList::from_iter([Command::new(NodeKey::new("n"), Part::Content, None, op)]);
    let rendered = CpuRenderer::new(SharedText::new())
        .render(&list, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("valid size");
    assert!(rendered.diagnostics.is_empty(), "{:?}", rendered.diagnostics);
    rendered.frame
}

/// Levels of difference from the background below which a pixel is not ink: `vello_cpu` leaks a level or two of coverage
/// past an outline (`EXTERNAL_DEPS.md` `vello_cpu`).
const FAINT: u8 = 8;

fn inked(frame: &Frame, rows: std::ops::Range<u32>) -> Vec<u32> {
    rows.flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            frame
                .pixel(x, y)
                .is_some_and(|pixel| pixel.iter().zip(BG).any(|(a, b)| a.abs_diff(b) > FAINT))
        })
        .map(|(x, _)| x)
        .collect()
}

#[test]
fn an_italic_word_leans_right_past_its_box_and_keeps_its_feet() {
    let word = "Hf";
    let large = |italic| Typography {
        size: 40.0,
        line_height: 48.0,
        ..body(italic)
    };
    let width = TextEngine::new().shape(word, &large(false), None).width.ceil();
    let rect = Rect::new(20.0, 0.0, width, 48.0);
    let upright = render(text_op(rect, word, large(false)));
    let italic = render(text_op(rect, word, large(true)));
    assert_ne!(upright, italic);
    let right_edge = |frame: &Frame, rows| inked(frame, rows).into_iter().max().expect("ink");
    let left_edge = |frame: &Frame, rows| inked(frame, rows).into_iter().min().expect("ink");
    // The tops of the letters lean right by a quarter of their height above the baseline, their feet stay.
    for edge in [right_edge, left_edge] {
        let lean = edge(&italic, 10..12) - edge(&upright, 10..12);
        assert!((5..=7).contains(&lean), "{lean}");
        assert!(edge(&italic, 33..35).abs_diff(edge(&upright, 33..35)) <= 2);
    }
    assert!(
        right_edge(&italic, 10..12) >= (rect.x + rect.width) as u32 + 5,
        "the lean is not cut at the box"
    );
}

#[test]
fn an_underline_and_a_line_through_are_solid_rows_of_the_fonts_thickness_across_the_line() {
    let large = Typography {
        size: 40.0,
        line_height: 48.0,
        ..body(false)
    };
    let word = "Hello";
    let shaped = TextEngine::new().shape(word, &large, None);
    let (left, right) = (20, 20 + shaped.width.round() as u32);
    let baseline = shaped.lines[0].baseline.round() as u32;
    let rect = Rect::new(20.0, 0.0, shaped.width.ceil(), 48.0);
    let solid = |frame: &Frame, y: u32| (left..right).all(|x| frame.pixel(x, y) == Some([255; 4]));
    let solid_rows = |frame: &Frame| (0..SIZE.1).filter(|&y| solid(frame, y)).collect::<Vec<_>>();
    // Noto Sans at 40 px: the underline 4 px under the baseline, the line-through 15 px over it, both 2 px thick.
    let under = render(decorated(rect, word, large.clone(), TextDecoration::UNDERLINE));
    assert_eq!(solid_rows(&under), [baseline + 4, baseline + 5]);
    for y in [baseline + 4, baseline + 5] {
        assert_eq!(under.pixel(left - 1, y), Some(BG), "the line starts with the text");
        assert_eq!(under.pixel(right, y), Some(BG), "and ends with it");
    }
    let through = render(decorated(rect, word, large.clone(), TextDecoration::LINE_THROUGH));
    assert_eq!(solid_rows(&through), [baseline - 15, baseline - 14]);
    let plain = render(text_op(rect, word, large));
    assert!(solid_rows(&plain).is_empty());
    let both = TextDecoration {
        underline: true,
        line_through: true,
        ..TextDecoration::NONE
    };
    let small = TextEngine::new().shape(word, &body(false), None);
    let small_rect = Rect::new(20.0, 0.0, small.width.ceil(), 20.0);
    let small_both = render(decorated(small_rect, word, body(false), both));
    let small_right = 20 + small.width.round() as u32;
    let rows: Vec<u32> = (0..SIZE.1)
        .filter(|&y| (left..small_right).all(|x| small_both.pixel(x, y) == Some([255; 4])))
        .collect();
    let small_baseline = small.lines[0].baseline.round() as u32;
    assert_eq!(rows, [small_baseline - 6, small_baseline + 1], "a pixel each at 14 px");
}

#[test]
fn whole_pixel_origins_draw_a_box_of_pixel_advances_at_a_fraction_of_a_pixel_as_at_the_nearest_whole_one() {
    let at = |x: f32, position: TextPosition| {
        let typography = Typography {
            advances: TextAdvances::Pixel,
            ..body(false)
        };
        let mut op = text_op(Rect::new(x, 8.0, 140.0, 24.0), "Minimum 1.5 ml", typography);
        if let Op::Text { raster, .. } = &mut op {
            *raster = TextRaster {
                position,
                ..TextRaster::PLAIN
            };
        }
        render(op)
    };
    assert_eq!(at(10.25, TextPosition::Whole), at(10.0, TextPosition::Whole));
    assert_eq!(at(9.75, TextPosition::Whole), at(10.0, TextPosition::Whole));
    assert_ne!(at(10.25, TextPosition::Quarter), at(10.0, TextPosition::Quarter));
}
