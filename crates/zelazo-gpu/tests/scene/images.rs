use zelazo_gpu::{PixelRect, read_pixels, wgpu};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Frame, compare};
use zelazo_scene::{Damage, DisplayList, MemoryAssets, Op, Rgba8Image, diff};
use zelazo_theme::{Color, Shadow, TextRaster};

use crate::*;

/// A picture with a gradient, hard color steps and, when asked, an alpha that fades to the right.
fn picture(width: u32, height: u32, seed: u8, translucent: bool) -> Rgba8Image {
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let step = if (x / 4 + y / 4) % 2 == 0 { 90 } else { 0 };
            let alpha = if translucent { 255 - x * 255 / width } else { 255 };
            data.extend([
                (x * 255 / width) as u8,
                (y * 255 / height) as u8 ^ seed,
                step + seed / 2,
                alpha as u8,
            ]);
        }
    }
    Rgba8Image { width, height, data }
}

pub(crate) fn media(rect: Rect, source: &str, clip: Option<Rect>) -> (Option<Rect>, Op) {
    (
        clip,
        Op::Image {
            rect,
            source: source.to_owned(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: zelazo_theme::Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        },
    )
}

#[test]
fn an_image_at_its_own_size_on_whole_pixels_is_exactly_the_reference() {
    let Some(mut bench) = bench() else { return };
    bench.assets = MemoryAssets::default()
        .with("opaque", picture(64, 48, 0, false))
        .with("fading", picture(64, 48, 40, true));
    let scene = list([
        media(Rect::new(10.0, 10.0, 64.0, 48.0), "opaque", None),
        media(Rect::new(100.0, 60.0, 64.0, 48.0), "fading", None),
    ]);
    let (result, stats) = bench.against_reference(&scene, 1);
    assert!(result.is_identical(), "{result:?}");
    assert_eq!((stats.textures, stats.texture_uploads, stats.draw_calls), (2, 2, 2));
    assert_eq!(stats.texture_bytes, 2 * 64 * 48 * 4);
}

#[test]
fn scaled_clipped_and_fractional_images_are_close_to_the_reference() {
    let Some(mut bench) = bench() else { return };
    bench.assets = MemoryAssets::default()
        .with("small", picture(16, 12, 0, false))
        .with("large", picture(300, 200, 90, true));
    let scene = list([
        (
            None,
            Op::Fill {
                rect: Rect::new(0.0, 0.0, 240.0, 160.0),
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgb(235, 238, 245),
            },
        ),
        media(Rect::new(8.0, 8.0, 120.0, 90.0), "small", None),
        media(Rect::new(100.5, 70.25, 90.0, 60.0), "large", None),
        (
            Some(Rect::new(150.0, 10.0, 40.0, 30.0)),
            Op::Video {
                rect: Rect::new(140.0, 0.0, 96.0, 72.0),
                source: "small".to_owned(),
                fit: zelazo_ir::MediaFit::Fill,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            },
        ),
    ]);
    let (result, stats) = bench.against_reference(&scene, 2);
    assert!(result.percent() < 0.5 && result.max_delta <= 8, "{result:?}");
    assert_eq!(
        (stats.textures, stats.draw_calls),
        (3, 3),
        "the video frame is its own texture"
    );
}

#[test]
fn a_pixelated_image_shows_its_nearest_pixels_as_the_reference_does() {
    let Some(mut bench) = bench() else { return };
    bench.assets = MemoryAssets::default().with("small", picture(16, 12, 0, false));
    let pixelated = |rect, source: &str| {
        (
            None,
            Op::Image {
                rect,
                source: source.to_owned(),
                fit: zelazo_ir::MediaFit::Fill,
                tint: zelazo_theme::Color::white(),
                sampling: zelazo_ir::Sampling::Nearest,
            },
        )
    };
    let scene = list([
        pixelated(Rect::new(8.0, 8.0, 128.0, 96.0), "small"),
        pixelated(Rect::new(150.0, 20.0, 51.0, 37.0), "small"),
        // At 150% every third pixel centre lies on the edge between two texels.
        pixelated(Rect::new(20.0, 112.0, 24.0, 18.0), "small"),
        media(Rect::new(150.0, 80.0, 64.0, 48.0), "small", None),
    ]);
    // Exact for the pixelated ones, within two levels for the blended one beside them (the sampler rounds apart).
    let (result, stats) = bench.against_reference(&scene, 2);
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(stats.textures, 2, "sampled two ways, two textures");
    let (drawn, _) = bench.draw(&scene);
    assert_eq!(
        drawn.pixel(8, 8),
        drawn.pixel(15, 15),
        "a block of 8 by 8 window pixels per picture pixel"
    );
}

#[test]
fn a_texture_is_rewritten_for_a_new_frame_kept_while_it_fits_and_freed_beyond_the_budget() {
    let Some(mut bench) = bench() else { return };
    let scene = list([
        media(Rect::new(10.0, 10.0, 64.0, 48.0), "stream", None),
        (
            None,
            Op::Fill {
                rect: Rect::new(80.0, 10.0, 20.0, 20.0),
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgb(1, 2, 3),
            },
        ),
        media(Rect::new(120.0, 10.0, 40.0, 30.0), "stream", None),
    ]);
    bench.assets = MemoryAssets::default().with("stream", picture(64, 48, 0, false));
    let (_, first) = bench.draw(&scene);
    assert_eq!((first.textures, first.texture_uploads, first.draw_calls), (1, 1, 1));
    let (_, again) = bench.draw(&scene);
    assert_eq!((again.textures, again.texture_uploads, again.texture_bytes), (1, 0, 0));

    bench.assets = MemoryAssets::default().with("stream", picture(64, 48, 200, false));
    let (result, next) = bench.against_reference(&scene, 6);
    assert_eq!(
        (next.textures, next.texture_uploads),
        (1, 1),
        "the next frame of the stream"
    );
    assert!(result.percent() < 1.0, "{result:?}");

    for _ in 0..3 {
        let (_, empty) = bench.draw(&DisplayList::default());
        assert_eq!(
            empty.textures, 1,
            "kept while it fits in the budget of undrawn textures"
        );
    }
    let (_, back) = bench.draw(&scene);
    assert_eq!(
        (back.textures, back.texture_uploads),
        (1, 0),
        "scrolled back, not sent again"
    );

    // Drawn at its own size, so the texture holds all of it (17 MiB), not a smaller level.
    let huge = list([media(Rect::new(0.0, 0.0, 2100.0, 2100.0), "huge", None)]);
    bench.assets = MemoryAssets::default().with("huge", picture(2100, 2100, 7, false));
    let (_, drawn) = bench.draw(&huge);
    assert_eq!(drawn.textures, 2);
    let (_, empty) = bench.draw(&DisplayList::default());
    assert_eq!(empty.textures, 2, "drawn in the frame before");
    let (_, empty) = bench.draw(&DisplayList::default());
    assert_eq!(empty.textures, 1, "larger than the budget alone; the stream still fits");
}

#[test]
fn drawing_over_keeps_what_the_target_already_shows() {
    let Some(mut bench) = bench() else { return };
    let fill = |rect, color| {
        (
            None,
            Op::Fill {
                rect,
                radii: zelazo_scene::Radii::ZERO,
                color,
            },
        )
    };
    let under = list([fill(Rect::new(0.0, 0.0, 120.0, 160.0), Color::rgb(200, 60, 40))]);
    let over = list([fill(Rect::new(100.0, 0.0, 40.0, 160.0), Color::rgba(0, 0, 255, 128))]);
    bench.draw(&under);
    bench.renderer.prepare(
        &bench.gpu.device,
        &bench.gpu.queue,
        &over,
        &bench.assets,
        SIZE,
        BACKGROUND,
    );
    let mut encoder = bench
        .gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    bench.renderer.draw_over(&mut encoder, &bench.target.view);
    bench.gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&bench.gpu.device, &bench.gpu.queue, &bench.target).expect("pixels read back");
    let frame = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    assert_eq!(frame.pixel(50, 80), Some([200, 60, 40, 255]), "untouched");
    assert_eq!(
        frame.pixel(200, 80),
        Some([24, 26, 32, 255]),
        "the background of the frame before"
    );
    let both = frame.pixel(110, 80).expect("a pixel");
    assert!(
        both[0].abs_diff(100) <= 1 && both[2].abs_diff(148) <= 1,
        "blended: {both:?}"
    );
}

#[test]
fn repainting_only_the_damaged_regions_gives_the_frame_a_full_draw_gives() {
    let Some(mut bench) = bench() else { return };
    bench.assets = MemoryAssets::default().with("photo", picture(40, 30, 0, true));
    let scene = |label: &str, x: f32, hovered: bool| {
        list([
            (
                None,
                Op::Shadow {
                    rect: Rect::new(20.0, 20.0, 120.0, 60.0),
                    radii: zelazo_scene::Radii::all(8.0),
                    shadow: Shadow {
                        x: 0.0,
                        y: 4.0,
                        blur: 12.0,
                        spread: 0.0,
                        color: Color::rgba(0, 0, 0, 140),
                    },
                },
            ),
            (
                None,
                Op::Fill {
                    rect: Rect::new(20.0, 20.0, 120.0, 60.0),
                    radii: zelazo_scene::Radii::all(8.0),
                    color: if hovered {
                        Color::rgb(70, 110, 220)
                    } else {
                        Color::rgb(50, 60, 80)
                    },
                },
            ),
            (
                None,
                Op::Text {
                    ink: None,
                    wrap: None,
                    raster: TextRaster::PLAIN,
                    placement: zelazo_ir::TextPlacement::default(),
                    rect: Rect::new(30.5, 40.0, 100.0, 20.0),
                    text: label.to_owned(),
                    typography: body(),
                    color: Color::rgb(240, 240, 240),
                    spans: Vec::new(),
                    decoration: zelazo_ir::TextDecoration::NONE,
                },
            ),
            media(Rect::new(x, 100.0, 40.0, 30.0), "photo", None),
            (
                None,
                Op::Fill {
                    rect: Rect::new(200.0, 10.0, 30.0, 140.0),
                    radii: zelazo_scene::Radii::ZERO,
                    color: Color::rgba(200, 200, 60, 128),
                },
            ),
        ])
    };
    let (before, after) = (scene("Wy jg", 150.0, false), scene("fj Ty", 170.5, true));
    bench.draw(&before);
    let Damage::Regions(regions) = diff(&before, &after).damage else {
        panic!("regions")
    };
    let regions: Vec<_> = regions
        .iter()
        .filter_map(|r| PixelRect::covering(r.x, r.y, r.width, r.height, SIZE))
        .map(|region| region.grown(SIZE))
        .collect();
    let covered: u32 = regions.iter().map(|r| r.width * r.height).sum();
    assert!(covered < SIZE.0 * SIZE.1 / 2, "a part of the frame: {regions:?}");
    bench.renderer.prepare(
        &bench.gpu.device,
        &bench.gpu.queue,
        &after,
        &bench.assets,
        SIZE,
        BACKGROUND,
    );
    let mut encoder = bench
        .gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    bench.renderer.draw_regions(&mut encoder, &bench.target.view, &regions);
    bench.gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&bench.gpu.device, &bench.gpu.queue, &bench.target).expect("pixels read back");
    let repainted = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    let (full, _) = bench.draw(&after);
    let result = compare(&full, &repainted, 0).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    assert_ne!(full, bench.draw(&before).0);
}

#[test]
fn a_picture_without_pixels_makes_no_texture() {
    let Some(mut bench) = bench() else { return };
    let empty = |width, height| picture(width, height, 0, false);
    bench.assets = MemoryAssets::default()
        .with("none", empty(0, 0))
        .with("flat", empty(8, 0))
        .with("thin", empty(0, 8));
    let places = ["none", "flat", "thin"].into_iter().zip([10.0, 80.0, 150.0]);
    let scene = list(places.map(|(source, x)| media(Rect::new(x, 10.0, 60.0, 40.0), source, None)));
    let (_, stats) = bench.draw(&scene);
    assert_eq!((stats.textures, stats.missing_media), (0, 3));
}
