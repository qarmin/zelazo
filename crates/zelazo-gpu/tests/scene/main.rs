//! The GPU scene renderer against the CPU reference on hand-made display lists, one per kind of drawing.
//! Needs a graphics adapter (lavapipe is enough); `ZELAZO_NO_GPU=1` says there is none.

mod atlas;
mod backdrop;
#[path = "../common/corners.rs"]
mod common_corners;
#[path = "../common/pictures.rs"]
mod common_pictures;
#[path = "../common/sliced.rs"]
mod common_sliced;
mod corners;
mod fixture;
mod images;
mod levels;
mod pictures;
mod regions;
mod round_clip;
mod sliced;
mod text_style;
mod turned;

use fixture::*;
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Frame, compare};
use zelazo_scene::{DisplayList, Op, SpanPaint};
use zelazo_theme::{Color, Shadow, TextCoverage, TextRaster};

/// With `ZELAZO_GPU_SOFTWARE=1` every comparison here runs on the software adapter (WARP, lavapipe), the one a
/// remote desktop or a virtual machine without a GPU gets.
#[test]
fn the_software_switch_gives_a_software_adapter() {
    let Some(bench) = bench() else { return };
    let kind = bench.gpu.adapter.get_info().device_type;
    if std::env::var(zelazo_gpu::SOFTWARE_VARIABLE).as_deref() == Ok("1") {
        assert_eq!(kind, zelazo_gpu::wgpu::DeviceType::Cpu, "{}", bench.gpu.describe());
    }
}

#[test]
fn an_empty_list_is_the_background_and_no_draw_call() {
    let Some(mut bench) = bench() else { return };
    let (frame, stats) = bench.draw(&DisplayList::default());
    assert_eq!((stats.instances, stats.draw_calls), (0, 0));
    assert_eq!(frame.pixel(0, 0), Some([24, 26, 32, 255]));
    assert_eq!(frame.pixel(SIZE.0 - 1, SIZE.1 - 1), Some([24, 26, 32, 255]));
}

#[test]
fn square_boxes_on_whole_pixels_are_exactly_the_reference() {
    let Some(mut bench) = bench() else { return };
    let scene = list([
        (
            None,
            Op::Fill {
                rect: Rect::new(10.0, 10.0, 100.0, 60.0),
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgb(200, 60, 40),
            },
        ),
        (
            Some(Rect::new(20.0, 20.0, 50.0, 100.0)),
            Op::Fill {
                rect: Rect::new(0.0, 40.0, 240.0, 50.0),
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgb(40, 90, 220),
            },
        ),
        (
            None,
            Op::Stroke {
                rect: Rect::new(120.0, 20.0, 80.0, 40.0),
                radii: zelazo_scene::Radii::ZERO,
                width: 1.0,
                color: Color::rgb(255, 255, 255),
            },
        ),
    ]);
    let (result, stats) = bench.against_reference(&scene, 0);
    assert!(result.is_identical(), "{result:?}");
    assert_eq!((stats.instances, stats.draw_calls, stats.glyphs), (3, 1, 0));
}

#[test]
fn rounded_translucent_and_fractional_boxes_differ_only_at_their_edges() {
    let Some(mut bench) = bench() else { return };
    let scene = list([
        (
            None,
            Op::Fill {
                rect: Rect::new(10.5, 10.25, 100.0, 60.0),
                radii: zelazo_scene::Radii::all(12.0),
                color: Color::rgb(200, 60, 40),
            },
        ),
        (
            Some(Rect::new(30.5, 0.0, 120.25, 160.0)),
            Op::Fill {
                rect: Rect::new(20.0, 50.0, 200.0, 80.0),
                radii: zelazo_scene::Radii::all(999.0),
                color: Color::rgba(40, 200, 120, 128),
            },
        ),
        (
            None,
            Op::Stroke {
                rect: Rect::new(130.0, 12.0, 90.0, 44.0),
                radii: zelazo_scene::Radii::all(8.0),
                width: 2.0,
                color: Color::rgba(255, 255, 255, 200),
            },
        ),
        (
            None,
            Op::Stroke {
                rect: Rect::new(150.0, 100.0, 60.0, 2.0),
                radii: zelazo_scene::Radii::ZERO,
                width: 1.0,
                color: Color::rgb(255, 220, 0),
            },
        ),
    ]);
    let (result, _) = bench.against_reference(&scene, 6);
    assert!(result.percent() < 0.5 && result.max_delta <= 40, "{result:?}");
}

#[test]
fn a_blurred_shadow_is_close_to_the_three_box_blur_of_the_reference() {
    let Some(mut bench) = bench() else { return };
    let shadow = |blur, spread| Shadow {
        x: 0.0,
        y: 6.0,
        blur,
        spread,
        color: Color::rgba(0, 0, 0, 160),
    };
    let card = Rect::new(40.0, 30.0, 150.0, 90.0);
    let scene = list([
        (
            None,
            Op::Fill {
                rect: Rect::new(0.0, 0.0, 240.0, 160.0),
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgb(235, 238, 245),
            },
        ),
        (
            None,
            Op::Shadow {
                rect: card,
                radii: zelazo_scene::Radii::all(10.0),
                shadow: shadow(24.0, 2.0),
            },
        ),
        (
            None,
            Op::Fill {
                rect: card,
                radii: zelazo_scene::Radii::all(10.0),
                color: Color::rgb(255, 255, 255),
            },
        ),
    ]);
    let (result, _) = bench.against_reference(&scene, 6);
    assert!(result.percent() < 1.0 && result.max_delta <= 12, "{result:?}");
    let sharp = list([(
        None,
        Op::Shadow {
            rect: card,
            radii: zelazo_scene::Radii::all(10.0),
            shadow: shadow(0.0, 0.0),
        },
    )]);
    let (result, _) = bench.against_reference(&sharp, 6);
    assert!(result.percent() < 0.2, "{result:?}");
}

#[test]
fn a_shadow_with_square_corners_follows_its_box_as_the_reference_does() {
    let Some(mut bench) = bench() else { return };
    let tab = Rect::new(30.0, 30.0, 170.0, 90.0);
    let ground = (
        None,
        Op::Fill {
            rect: Rect::new(0.0, 0.0, 240.0, 160.0),
            radii: zelazo_scene::Radii::ZERO,
            color: Color::rgb(235, 238, 245),
        },
    );
    let shadowed = |corners, blur| {
        list([
            ground.clone(),
            (
                None,
                Op::Shadow {
                    rect: tab,
                    radii: zelazo_scene::Radii::only(24.0, corners),
                    shadow: Shadow {
                        x: 0.0,
                        y: 0.0,
                        blur,
                        spread: 0.0,
                        color: Color::rgba(0, 0, 0, 200),
                    },
                },
            ),
        ])
    };
    for corners in [[true, true, false, false], [true, false, false, true]] {
        let (result, _) = bench.against_reference(&shadowed(corners, 16.0), 6);
        assert!(
            result.percent() < 1.0 && result.max_delta <= 12,
            "{corners:?}: {result:?}"
        );
        let (result, _) = bench.against_reference(&shadowed(corners, 0.0), 6);
        assert!(result.percent() < 0.2, "{corners:?} sharp: {result:?}");
    }
    let (round, _) = bench.draw(&shadowed([true; 4], 0.0));
    let (top, _) = bench.draw(&shadowed([true, true, false, false], 0.0));
    let corner = (31, 118);
    assert_ne!(
        round.pixel(corner.0, corner.1),
        top.pixel(corner.0, corner.1),
        "the bottom left is square"
    );
    assert_eq!(round.pixel(31, 31), top.pixel(31, 31), "the top left is round in both");
}

#[test]
fn text_matches_the_reference_hinted_or_not_with_either_coverage_and_reuses_the_atlas() {
    let Some(mut bench) = bench() else { return };
    let fuller = TextRaster {
        coverage: TextCoverage::Fuller,
        ..TextRaster::default()
    };
    let lifted = TextRaster {
        coverage: TextCoverage::Lifted(zelazo_theme::Lift::new(50).expect("a lift")),
        ..TextRaster::default()
    };
    let whole = TextRaster {
        position: zelazo_theme::TextPosition::Whole,
        ..TextRaster::PLAIN
    };
    let mut drawn = Vec::new();
    for raster in [TextRaster::PLAIN, TextRaster::default(), fuller, lifted, whole] {
        let line = |y: f32, text: &str, clip| {
            (
                clip,
                Op::Text {
                    ink: None,
                    wrap: None,
                    raster,
                    placement: zelazo_ir::TextPlacement::default(),
                    rect: Rect::new(12.0, y, 220.0, 20.0),
                    text: text.to_owned(),
                    typography: body(),
                    color: Color::rgb(236, 238, 242),
                    spans: Vec::new(),
                    decoration: zelazo_ir::TextDecoration::NONE,
                },
            )
        };
        let scene = list([
            line(10.0, "Zażółć gęślą jaźń", None),
            line(40.5, "The quick brown fox 0123456789", None),
            line(
                70.0,
                "clipped in the middle of a word",
                Some(Rect::new(0.0, 0.0, 100.0, 160.0)),
            ),
            line(400.0, "below the window", None),
        ]);
        // Both renderers put glyphs on the same grid and fill them alike: only the blend may round differently, by
        // one step per rounding. Lavapipe stays within 1; Intel's blender (DX12, Vulkan and GL alike) rounds both the
        // premultiplied ink and the blend its own way, and a steep curve (`Fuller`) adds them up to 2 on a few pixels.
        let (result, first) = bench.against_reference(&scene, 2);
        assert!(result.differing == 0 && result.max_delta <= 2, "{raster:?}: {result:?}");
        assert_eq!((first.drawn, first.skipped), (3, 1));
        assert!(first.glyphs > 40 && first.glyphs_rasterized > 20, "{first:?}");
        assert!(first.glyphs_rasterized <= first.atlas_glyphs);

        let (_, second) = bench.against_reference(&scene, 24);
        assert_eq!(second.glyphs_rasterized, 0, "every glyph is already in the atlas");
        assert_eq!((second.glyphs, second.atlas_glyphs), (first.glyphs, first.atlas_glyphs));
        assert_eq!(second.draw_calls, 1);
        drawn.push(bench.draw(&scene).0);
    }
    let ink = |frame: &Frame| frame.data().iter().map(|&byte| u64::from(byte)).sum::<u64>();
    let [plain, hinted, full, half] = [0, 1, 2, 3].map(|index| ink(&drawn[index]));
    assert_ne!(plain, hinted, "hinting moves edges");
    assert!(full > hinted, "the fuller curve adds ink: {full} <= {hinted}");
    assert!(
        hinted < half && half < full,
        "lifted halfway: {hinted} < {half} < {full}"
    );
    assert_ne!(drawn[0], drawn[4], "whole pixels move glyphs set on quarters");
}

#[test]
fn colored_spans_of_a_text_match_the_reference_glyph_by_glyph() {
    let Some(mut bench) = bench() else { return };
    let red = Color::rgb(255, 40, 40);
    let line = |spans: Vec<SpanPaint>| {
        list([(
            None,
            Op::Text {
                ink: None,
                wrap: None,
                raster: TextRaster::PLAIN,
                placement: zelazo_ir::TextPlacement::default(),
                rect: Rect::new(12.0, 10.0, 220.0, 20.0),
                text: "Zażółć gęślą jaźń".to_owned(),
                typography: body(),
                color: Color::rgb(236, 238, 242),
                spans,
                decoration: zelazo_ir::TextDecoration::NONE,
            },
        )])
    };
    // "żół" and "ślą".
    let spans = vec![
        SpanPaint {
            start: 2,
            end: 8,
            color: Some(red),
            ..SpanPaint::default()
        },
        SpanPaint {
            start: 13,
            end: 18,
            color: Some(Color::rgb(60, 220, 90)),
            ..SpanPaint::default()
        },
    ];
    let colored = line(spans);
    let (result, _) = bench.against_reference(&colored, 24);
    assert!(result.percent() < 0.5 && result.max_delta <= 64, "{result:?}");
    let (drawn, _) = bench.draw(&colored);
    let (plain, _) = bench.draw(&line(Vec::new()));
    let reddish = |frame: &Frame| {
        (0..40)
            .flat_map(|y| (0..240).map(move |x| (x, y)))
            .filter(|&(x, y)| frame.pixel(x, y).is_some_and(|[r, g, ..]| r > g.saturating_add(60)))
            .count()
    };
    assert!(reddish(&drawn) > 20, "the span is red on the GPU");
    assert_eq!(reddish(&plain), 0);
}

#[test]
fn a_missing_image_is_the_same_placeholder_as_in_the_reference() {
    let Some(mut bench) = bench() else { return };
    let scene = list([(
        None,
        Op::Image {
            rect: Rect::new(20.0, 20.0, 64.0, 48.0),
            source: "missing".to_owned(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: zelazo_theme::Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        },
    )]);
    let (drawn, stats) = bench.draw(&scene);
    assert_eq!((stats.missing_media, stats.textures, stats.draw_calls), (1, 0, 1));
    let reference = bench
        .reference
        .render(&scene, SIZE.0, SIZE.1, BACKGROUND, &bench.assets)
        .expect("a reference frame");
    let result = compare(&reference.frame, &drawn, 1).expect("equal sizes");
    assert_eq!(result.differing, 0, "{result:?}");
}
