//! The glow renderer against the CPU reference: every kind of drawing the wgpu renderer is tested with, with the
//! limits of those tests, at every level of OpenGL (`GlLevel`). Needs EGL with a device (Mesa's llvmpipe is enough); `ZELAZO_NO_GPU=1` says there is none.
#![cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]

mod atlas;
mod backdrop;
#[path = "../common/corners.rs"]
mod common_corners;
#[path = "../common/pictures.rs"]
mod common_pictures;
#[path = "../common/sliced.rs"]
mod common_sliced;
mod corners;
#[cfg(target_os = "linux")]
mod dmabuf;
mod fixture;
mod frames;
mod levels;
mod native;
mod oriented;
mod pictures;
mod regions;
mod round_clip;
mod sliced;
#[path = "../common/strided.rs"]
mod strided;
mod turned;
#[cfg(target_os = "linux")]
#[path = "../common/udmabuf.rs"]
mod udmabuf;

use fixture::*;
use zelazo_gpu::gl::GlLevel;
use zelazo_ir::{GradientShape, LineCap, TextPlacement};
use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, MemoryAssets, NoAssets, Op, Radii, polyline_bounds};
use zelazo_theme::{Color, Shadow, TextCoverage, TextRaster, Theme};

#[test]
fn square_boxes_on_whole_pixels_are_exactly_the_reference() {
    for mut bench in benches() {
        let (frame, stats) = bench.draw(&DisplayList::default(), &NoAssets);
        assert_eq!((stats.instances, stats.draw_calls), (0, 0));
        assert_eq!(frame.pixel(0, 0), Some([24, 26, 32, 255]));
        assert_eq!(frame.pixel(SIZE.0 - 1, SIZE.1 - 1), Some([24, 26, 32, 255]));
        let scene = DisplayList::from_iter(vec![
            fill("a", Rect::new(10.0, 10.0, 100.0, 60.0), 0.0, Color::rgb(200, 60, 40)),
            at(
                "clipped",
                Some(Rect::new(20.0, 20.0, 50.0, 100.0)),
                Op::Fill {
                    rect: Rect::new(0.0, 40.0, 240.0, 50.0),
                    radii: zelazo_scene::Radii::ZERO,
                    color: Color::rgb(40, 90, 220),
                },
            ),
            // Near the top only: a frame drawn upside down would not be the reference.
            fill("top", Rect::new(200.0, 2.0, 30.0, 6.0), 0.0, Color::rgb(255, 255, 255)),
        ]);
        let (result, stats) = bench.against(&scene, &NoAssets, 0);
        assert!(result.is_identical(), "{result:?}");
        assert_eq!((stats.instances, stats.draw_calls, stats.glyphs), (3, 1, 0));
    }
}

#[test]
fn rounded_boxes_borders_shadows_and_gradients_are_close_to_the_reference() {
    for mut bench in benches() {
        let card = Rect::new(120.0, 70.0, 100.0, 70.0);
        let shadow = Shadow {
            x: 0.0,
            y: 6.0,
            blur: 24.0,
            spread: 2.0,
            color: Color::rgba(0, 0, 0, 160),
        };
        let gradient = |key: &str, rect, corners, shape| {
            let stops = vec![
                Color::rgb(255, 43, 214),
                Color::rgba(0, 229, 255, 120),
                // Packed into a float as an odd number above 2^23, which rounding must leave alone.
                Color::rgb(255, 0, 255),
            ];
            at(
                key,
                None,
                Op::Gradient {
                    rect,
                    radii: zelazo_scene::Radii::only(12.0, corners),
                    stops,
                    angle: 20.0,
                    shape,
                },
            )
        };
        let scene = DisplayList::from_iter(vec![
            fill(
                "ground",
                Rect::new(0.0, 0.0, 240.0, 160.0),
                0.0,
                Color::rgb(235, 238, 245),
            ),
            fill(
                "round",
                Rect::new(10.5, 10.25, 100.0, 40.0),
                12.0,
                Color::rgb(200, 60, 40),
            ),
            fill(
                "pill",
                Rect::new(20.0, 30.0, 80.0, 30.0),
                999.0,
                Color::rgba(40, 200, 120, 128),
            ),
            stroke("border", Rect::new(130.0, 12.0, 90.0, 44.0), Radii::all(8.0), 2.0),
            stroke(
                "joined",
                Rect::new(10.0, 70.0, 50.0, 30.0),
                Radii::only(10.0, [true, false, false, true]),
                2.5,
            ),
            stroke("ring", Rect::new(70.0, 70.0, 30.0, 30.0), Radii::all(15.0), 4.0),
            stroke(
                "four",
                Rect::new(110.0, 70.0, 50.0, 30.0),
                Radii::new([14.0, 4.0, 0.0, 9.0]),
                2.5,
            ),
            at(
                "shadow",
                None,
                Op::Shadow {
                    rect: card,
                    radii: zelazo_scene::Radii::all(10.0),
                    shadow,
                },
            ),
            fill("card", card, 10.0, Color::rgb(255, 255, 255)),
            gradient(
                "linear",
                Rect::new(10.0, 110.0, 60.0, 40.0),
                [false, false, true, true],
                GradientShape::Linear,
            ),
            gradient(
                "radial",
                Rect::new(80.0, 110.0, 30.0, 40.0),
                [true; 4],
                GradientShape::Radial,
            ),
            gradient(
                "conic",
                Rect::new(200.0, 110.0, 36.0, 36.0),
                [true; 4],
                GradientShape::Conic,
            ),
        ]);
        let (result, stats) = bench.against(&scene, &NoAssets, 6);
        assert!(result.percent() < 1.0 && result.max_delta <= 40, "{result:?}");
        assert_eq!(
            (stats.instances, stats.draw_calls),
            (15, 5),
            "a quad per stretch of a gradient, a draw call per run of quads of one class"
        );
    }
}

#[test]
fn rows_of_alternating_classes_take_a_draw_call_per_class_on_opengl_es_2_and_keep_their_pixels() {
    for mut bench in benches() {
        let mut commands = Vec::new();
        for row in 0..6 {
            let y = 4.0 + row as f32 * 22.0;
            commands.push(fill(
                &format!("row{row}"),
                Rect::new(8.0, y, 150.0, 18.0),
                6.0,
                Color::rgb(60, 80, 200),
            ));
            commands.push(fill(
                &format!("mark{row}"),
                Rect::new(16.0, y + 4.0, 10.0, 10.0),
                0.0,
                Color::rgb(250, 250, 250),
            ));
        }
        // Over every row and mark: it has to stay after all of them, in a call of its own.
        commands.push(fill(
            "over",
            Rect::new(12.0, 0.0, 30.0, 150.0),
            8.0,
            Color::rgba(200, 40, 40, 160),
        ));
        let scene = DisplayList::from_iter(commands);
        let (result, stats) = bench.against(&scene, &NoAssets, 6);
        assert!(result.percent() < 1.0 && result.max_delta <= 40, "{result:?}");
        let calls = if bench.level() == GlLevel::Gles2 { 3 } else { 13 };
        assert_eq!(stats.draw_calls, calls, "{:?}", bench.level());
    }
}

#[test]
fn text_matches_the_reference_hinted_or_not_with_either_coverage_and_reuses_the_atlas() {
    for mut bench in benches() {
        let fuller = TextRaster {
            coverage: TextCoverage::Fuller,
            ..TextRaster::default()
        };
        let lifted = TextRaster {
            coverage: TextCoverage::Lifted(zelazo_theme::Lift::new(30).expect("a lift")),
            ..TextRaster::default()
        };
        let typography = Theme::dark().typography(&"type.body".into()).expect("the body style");
        let whole = TextRaster {
            position: zelazo_theme::TextPosition::Whole,
            ..TextRaster::PLAIN
        };
        for raster in [TextRaster::PLAIN, TextRaster::default(), fuller, lifted, whole] {
            let text = |key: &str, y: f32, text: &str, clip| {
                let op = Op::Text {
                    ink: None,
                    wrap: None,
                    raster,
                    placement: TextPlacement::default(),
                    rect: Rect::new(12.0, y, 220.0, 20.0),
                    text: text.to_owned(),
                    typography: typography.clone(),
                    color: Color::rgb(236, 238, 242),
                    spans: Vec::new(),
                    decoration: zelazo_ir::TextDecoration::NONE,
                };
                at(key, clip, op)
            };
            let scene = DisplayList::from_iter(vec![
                text("a", 10.0, "Zażółć gęślą jaźń", None),
                text("b", 40.5, "The quick brown fox 0123456789", None),
                text(
                    "c",
                    70.0,
                    "clipped in the middle",
                    Some(Rect::new(0.0, 0.0, 100.0, 160.0)),
                ),
                text("d", 400.0, "below the window", None),
            ]);
            // Both renderers put glyphs on the same grid and fill them alike: only the blend may round differently.
            let (result, first) = bench.against(&scene, &NoAssets, 2);
            assert!(result.differing == 0 && result.max_delta <= 2, "{raster:?}: {result:?}");
            assert_eq!((first.drawn, first.skipped), (3, 1));
            assert!(first.glyphs > 40 && first.glyphs_rasterized > 20, "{first:?}");
            let (_, second) = bench.against(&scene, &NoAssets, 24);
            assert_eq!(second.glyphs_rasterized, 0, "every glyph is already in the atlas");
            assert_eq!((second.glyphs, second.draw_calls), (first.glyphs, 1));
            assert_eq!(second.instance_bytes, 0, "nothing changed, nothing sent");
        }
    }
}

#[test]
fn images_match_the_reference_and_their_textures_stay_within_the_budget() {
    for mut bench in benches() {
        let assets = MemoryAssets::default()
            .with("opaque", picture(64, 48, 0, false))
            .with("fading", picture(64, 48, 40, true));
        let exact = DisplayList::from_iter(vec![
            image(Rect::new(10.0, 10.0, 64.0, 48.0), "opaque", None),
            image(Rect::new(100.0, 60.0, 64.0, 48.0), "fading", None),
            image(Rect::new(180.0, 10.0, 20.0, 20.0), "missing", None),
        ]);
        let (result, stats) = bench.against(&exact, &assets, 1);
        assert!(result.is_identical(), "{result:?}");
        // Small pictures share a texture, each with its edge repeated around it: one run for both, and the
        // placeholder of the missing image is a box of the plain program.
        assert_eq!((stats.textures, stats.texture_uploads, stats.draw_calls), (1, 2, 2));
        assert_eq!((stats.texture_bytes, stats.missing_media), (2 * 66 * 50 * 4, 1));
        let (_, again) = bench.draw(&exact, &assets);
        assert_eq!((again.textures, again.texture_uploads), (1, 0));

        let assets = MemoryAssets::default()
            .with("opaque", picture(16, 12, 0, false))
            .with("large", picture(300, 200, 90, true));
        let scaled = DisplayList::from_iter(vec![
            fill(
                "ground",
                Rect::new(0.0, 0.0, 240.0, 160.0),
                0.0,
                Color::rgb(235, 238, 245),
            ),
            image(Rect::new(8.0, 8.0, 120.0, 90.0), "opaque", None),
            image(
                Rect::new(100.5, 70.25, 90.0, 60.0),
                "large",
                Some(Rect::new(110.0, 80.0, 60.0, 40.0)),
            ),
        ]);
        let (result, stats) = bench.against(&scaled, &assets, 2);
        assert!(result.percent() < 0.5 && result.max_delta <= 8, "{result:?}");
        assert_eq!(
            (stats.textures, stats.texture_uploads),
            (2, 2),
            "another size, a new place in the shared texture; a large picture, a texture of its own"
        );
        let (_, empty) = bench.draw(&DisplayList::default(), &assets);
        assert_eq!(empty.textures, 2, "kept for one frame");
        let (_, empty) = bench.draw(&DisplayList::default(), &assets);
        assert_eq!(
            empty.textures, 1,
            "the shared texture is gone, the large picture fits in the budget"
        );
        let (_, back) = bench.draw(&scaled, &assets);
        assert_eq!(
            (back.textures, back.texture_uploads),
            (2, 1),
            "only the small picture is sent again"
        );
    }
}

#[test]
fn a_shadow_with_square_corners_is_close_to_the_reference() {
    for mut bench in benches() {
        let shadow = |rect, corners, blur| {
            at(
                "shadow",
                None,
                Op::Shadow {
                    rect,
                    radii: zelazo_scene::Radii::only(20.0, corners),
                    shadow: Shadow {
                        x: 0.0,
                        y: 4.0,
                        blur,
                        spread: 1.0,
                        color: Color::rgba(0, 0, 0, 180),
                    },
                },
            )
        };
        let scene = DisplayList::from_iter(vec![
            fill(
                "ground",
                Rect::new(0.0, 0.0, 240.0, 160.0),
                0.0,
                Color::rgb(235, 238, 245),
            ),
            shadow(Rect::new(20.0, 20.0, 90.0, 60.0), [true, true, false, false], 14.0),
            shadow(Rect::new(140.0, 20.0, 80.0, 110.0), [false, true, true, false], 0.0),
        ]);
        let (result, _) = bench.against(&scene, &NoAssets, 6);
        assert!(
            result.percent() < 1.0 && result.max_delta <= 16,
            "{:?}: {result:?}",
            bench.level()
        );
    }
}

#[test]
fn a_pixelated_image_shows_its_nearest_pixels_as_the_reference_does() {
    for mut bench in benches() {
        let assets = MemoryAssets::default().with("small", picture(16, 12, 0, false));
        let pixelated = |rect, key: &str| {
            let op = Op::Image {
                rect,
                source: "small".to_owned(),
                fit: zelazo_ir::MediaFit::Fill,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Nearest,
            };
            at(key, None, op)
        };
        let scene = DisplayList::from_iter(vec![
            pixelated(Rect::new(8.0, 8.0, 128.0, 96.0), "big"),
            pixelated(Rect::new(150.0, 20.0, 51.0, 37.0), "odd"),
            pixelated(Rect::new(20.0, 112.0, 24.0, 18.0), "half"),
        ]);
        let (result, stats) = bench.against(&scene, &assets, 0);
        assert!(result.is_identical(), "{:?}: {result:?}", bench.level());
        assert_eq!(stats.textures, 1, "a texture of its own, sampled at its nearest texels");
    }
}

#[test]
fn lines_and_polygons_are_close_to_the_reference() {
    for mut bench in benches() {
        let zigzag: Vec<[f32; 2]> = (0..12)
            .map(|i| [10.0 + i as f32 * 18.0, if i % 2 == 0 { 60.0 } else { 30.0 }])
            .collect();
        let star = vec![
            [60.0, 80.0],
            [75.0, 150.0],
            [20.0, 105.0],
            [100.0, 105.0],
            [45.0, 150.0],
        ];
        let shape = vec![
            [130.0, 90.0],
            [220.0, 80.0],
            [200.0, 150.0],
            [170.0, 120.0],
            [140.0, 150.0],
        ];
        let polygon = |key: &str, points: Vec<[f32; 2]>| {
            let op = Op::Polygon {
                rect: polyline_bounds(&points, 0.0),
                points,
                color: Color::rgba(0, 229, 255, 200),
            };
            at(key, None, op)
        };
        let scene = DisplayList::from_iter(vec![
            line("flat", vec![[10.0, 10.0], [200.0, 10.0]], 2.0, LineCap::Round, None),
            line("thin", vec![[10.5, 15.25], [180.0, 25.0]], 0.5, LineCap::Butt, None),
            line("zigzag", zigzag, 3.0, LineCap::Round, None),
            line(
                "dashed",
                vec![[10.0, 70.0], [230.0, 74.0]],
                2.0,
                LineCap::Butt,
                Some([6.0, 4.0]),
            ),
            polygon("shape", shape),
            polygon("star", star.into_iter().take(3).collect()),
        ]);
        let (result, _) = bench.against(&scene, &NoAssets, 24);
        // A segment is topped up over the one before it, so joints cover as much as the reference's.
        assert_eq!(result.differing, 0, "{:?}: {result:?}", bench.level());
    }
}
