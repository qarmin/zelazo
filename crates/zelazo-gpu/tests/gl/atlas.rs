//! The glyph atlas starts small and grows within the frame that does not fit, at every level of OpenGL.

use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, NoAssets, Op};
use zelazo_theme::{Color, TextRaster, Theme};

use crate::fixture::{at, benches};

/// `text` at sizes `from` and up a step of `step` apart, 40 of them, in rows over each other.
fn sized(text: &str, from: f32, step: f32) -> DisplayList {
    let body = Theme::dark().typography(&"type.body".into()).expect("the body style");
    DisplayList::from_iter((0..40_u8).map(|index| {
        let (column, row) = (f32::from(index % 4), f32::from(index / 4));
        let size = from + step * f32::from(index);
        let op = Op::Text {
            ink: None,
            wrap: None,
            raster: TextRaster::PLAIN,
            placement: zelazo_ir::TextPlacement::default(),
            rect: Rect::new(column * 60.0, row * 14.0, 200.0, size * 1.3),
            text: text.to_owned(),
            typography: zelazo_theme::Typography {
                size,
                line_height: size * 1.3,
                ..body.clone()
            },
            color: Color::rgb(236, 238, 242),
            spans: Vec::new(),
            decoration: zelazo_ir::TextDecoration::NONE,
        };
        at(&format!("text{index}"), None, op)
    }))
}

/// "Wg" at every even size from 60 to 138: more glyph pixels than the first atlas holds.
fn many_sizes() -> DisplayList {
    sized("Wg", 60.0, 2.0)
}

#[test]
fn a_frame_with_more_glyphs_than_the_first_atlas_grows_it_and_loses_none() {
    for mut bench in benches() {
        let level = bench.level();
        let (_, before) = bench.draw(&DisplayList::default(), &NoAssets);
        assert_eq!(before.atlas_side, 512);
        let (growing, grown) = bench.draw(&many_sizes(), &NoAssets);
        assert!(
            grown.atlas_side > 512 && grown.atlas_resets == 0,
            "{level:?}: {grown:?}"
        );
        let (warm, again) = bench.draw(&many_sizes(), &NoAssets);
        assert_eq!(
            (again.glyphs_rasterized, again.atlas_side, again.glyphs),
            (0, grown.atlas_side, grown.glyphs),
            "{level:?}"
        );
        assert_eq!(
            growing, warm,
            "{level:?}: the frame that grew the atlas is the frame drawn from it"
        );
        let (result, _) = bench.against(&many_sizes(), &NoAssets, 24);
        assert!(result.percent() < 0.5, "{level:?}: {result:?}");
    }
}

#[test]
fn glyphs_not_drawn_lately_make_room_before_the_atlas_grows() {
    for mut bench in benches() {
        let level = bench.level();
        let (first, second) = (sized("Wg", 30.0, 1.0), sized("Mq", 30.0, 1.0));
        let (_, filled) = bench.draw(&first, &NoAssets);
        assert_eq!(
            (filled.atlas_side, filled.atlas_evicted),
            (512, 0),
            "{level:?}: {filled:?}"
        );
        let (evicting, other) = bench.draw(&second, &NoAssets);
        assert_eq!((other.atlas_side, other.atlas_resets), (512, 0), "{level:?}: {other:?}");
        assert!(other.atlas_evicted > 0, "{level:?}: {other:?}");
        let (steady, _) = bench.draw(&second, &NoAssets);
        assert_eq!(
            evicting, steady,
            "{level:?}: the frame that evicted is the frame drawn from the atlas after"
        );
    }
}

/// "Wg" at 900 pixels, larger than the atlas takes, with its edges and a hole crossing the window, and a small label
/// over it from the atlas.
fn huge() -> DisplayList {
    let body = Theme::dark().typography(&"type.body".into()).expect("the body style");
    let text = |key: &str, rect: Rect, text: &str, size: f32, color: Color| {
        let op = Op::Text {
            ink: None,
            wrap: None,
            raster: TextRaster::PLAIN,
            placement: zelazo_ir::TextPlacement::default(),
            rect,
            text: text.to_owned(),
            typography: zelazo_theme::Typography {
                size,
                line_height: size * 1.2,
                ..body.clone()
            },
            color,
            spans: Vec::new(),
            decoration: zelazo_ir::TextDecoration::NONE,
        };
        at(key, None, op)
    };
    DisplayList::from_iter([
        text(
            "big",
            Rect::new(-300.5, -620.25, 2000.0, 1100.0),
            "Wg",
            900.0,
            Color::rgba(236, 200, 120, 220),
        ),
        text(
            "small",
            Rect::new(10.0, 10.0, 200.0, 20.0),
            "over",
            14.0,
            Color::rgb(255, 255, 255),
        ),
    ])
}

#[test]
fn a_glyph_too_big_for_the_atlas_is_drawn_as_the_reference_fills_it() {
    for mut bench in benches() {
        let level = bench.level();
        let (first, stats) = bench.draw(&huge(), &NoAssets);
        assert!(stats.glyphs >= 5, "{level:?}: the big glyphs count as drawn: {stats:?}");
        assert_eq!(stats.atlas_side, 512, "{level:?}: the big glyphs stay out of the atlas");
        let (again, _) = bench.draw(&huge(), &NoAssets);
        assert_eq!(first, again, "{level:?}: the kept picture draws the same frame");
        let (result, _) = bench.against(&huge(), &NoAssets, 2);
        assert!(result.percent() < 0.1, "{level:?}: {result:?}");
    }
}
