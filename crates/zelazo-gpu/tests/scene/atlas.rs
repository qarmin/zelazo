//! The glyph atlas starts small and grows within the frame that does not fit, so no glyph of that frame is lost.

use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, Op};
use zelazo_theme::{Color, TextRaster};

use crate::fixture::{bench, body, list};

/// `text` at sizes `from` and up a step of `step` apart, 40 of them, in rows over each other.
pub(crate) fn sized(text: &str, from: f32, step: f32) -> DisplayList {
    list((0..40_u8).map(|index| {
        let (column, row) = (f32::from(index % 4), f32::from(index / 4));
        let size = from + step * f32::from(index);
        (
            None,
            Op::Text {
                ink: None,
                wrap: None,
                raster: TextRaster::PLAIN,
                placement: zelazo_ir::TextPlacement::default(),
                rect: Rect::new(column * 60.0, row * 14.0, 200.0, size * 1.3),
                text: text.to_owned(),
                typography: zelazo_theme::Typography {
                    size,
                    line_height: size * 1.3,
                    ..body()
                },
                color: Color::rgb(236, 238, 242),
                spans: Vec::new(),
                decoration: zelazo_ir::TextDecoration::NONE,
            },
        )
    }))
}

/// "Wg" at every even size from 60 to 138: more glyph pixels than the first atlas holds.
fn many_sizes() -> DisplayList {
    sized("Wg", 60.0, 2.0)
}

#[test]
fn a_frame_with_more_glyphs_than_the_first_atlas_grows_it_and_loses_none() {
    let Some(mut bench) = bench() else { return };
    let (_, before) = bench.draw(&list([]));
    assert_eq!(before.atlas_side, 512);
    let (growing, grown) = bench.draw(&many_sizes());
    assert!(grown.atlas_side > 512, "{grown:?}");
    assert_eq!(grown.atlas_resets, 0, "grown, not emptied");
    let (warm, again) = bench.draw(&many_sizes());
    assert_eq!(
        (again.glyphs_rasterized, again.atlas_side, again.glyphs),
        (0, grown.atlas_side, grown.glyphs),
        "every glyph drawn while the atlas grew"
    );
    assert_eq!(
        growing, warm,
        "the frame that grew the atlas is the frame drawn from it"
    );
    let (result, _) = bench.against_reference(&many_sizes(), 24);
    assert!(result.percent() < 0.5, "{result:?}");
}

#[test]
fn glyphs_not_drawn_lately_make_room_before_the_atlas_grows() {
    let Some(mut bench) = bench() else { return };
    let (first, second) = (sized("Wg", 30.0, 1.0), sized("Mq", 30.0, 1.0));
    let (_, filled) = bench.draw(&first);
    assert_eq!((filled.atlas_side, filled.atlas_evicted), (512, 0), "{filled:?}");
    let (drawn, other) = bench.draw(&second);
    assert_eq!((other.atlas_side, other.atlas_resets), (512, 0), "{other:?}");
    assert!(other.atlas_evicted > 0, "{other:?}");
    let mut fresh = bench_or_skip();
    assert_eq!(
        drawn,
        fresh.draw(&second).0,
        "the frame drawn after evicting is the frame of a fresh atlas"
    );
    let (_, back) = bench.draw(&first);
    assert_eq!((back.atlas_side, back.atlas_resets), (512, 0), "{back:?}");
}

fn bench_or_skip() -> crate::fixture::Bench {
    bench().expect("the bench above had a GPU")
}

/// "Wg" at 900 pixels, larger than the atlas takes, with its edges and a hole crossing the window, and a small label
/// over it from the atlas.
fn huge() -> DisplayList {
    let text = |rect: Rect, text: &str, size: f32, color: Color| Op::Text {
        ink: None,
        wrap: None,
        raster: TextRaster::PLAIN,
        placement: zelazo_ir::TextPlacement::default(),
        rect,
        text: text.to_owned(),
        typography: zelazo_theme::Typography {
            size,
            line_height: size * 1.2,
            ..body()
        },
        color,
        spans: Vec::new(),
        decoration: zelazo_ir::TextDecoration::NONE,
    };
    list([
        (
            None,
            text(
                Rect::new(-300.5, -620.25, 2000.0, 1100.0),
                "Wg",
                900.0,
                Color::rgba(236, 200, 120, 220),
            ),
        ),
        (
            None,
            text(
                Rect::new(10.0, 10.0, 200.0, 20.0),
                "over",
                14.0,
                Color::rgb(255, 255, 255),
            ),
        ),
    ])
}

/// The share of pixels of `frame` that are not the background.
fn inked(frame: &zelazo_raster_cpu::Frame) -> f64 {
    let background = crate::fixture::BACKGROUND;
    let pixels = frame.data().as_chunks::<4>().0;
    let total = pixels.len();
    let painted = pixels
        .iter()
        .filter(|&&[r, g, b, _]| [r, g, b] != [background.r, background.g, background.b])
        .count();
    painted as f64 / total as f64
}

#[test]
fn a_glyph_too_big_for_the_atlas_is_drawn_as_the_reference_fills_it() {
    let Some(mut bench) = bench() else { return };
    let (first, stats) = bench.draw(&huge());
    assert!(stats.glyphs >= 5, "the big glyphs count as drawn: {stats:?}");
    assert_eq!(stats.atlas_side, 512, "the big glyphs stay out of the atlas: {stats:?}");
    let share = inked(&first);
    assert!(share > 0.1 && share < 0.95, "part of the window is inked: {share}");
    let (again, _) = bench.draw(&huge());
    assert_eq!(first, again, "the kept picture draws the same frame");
    let (result, _) = bench.against_reference(&huge(), 2);
    assert!(result.percent() < 0.1, "{result:?}");
}
