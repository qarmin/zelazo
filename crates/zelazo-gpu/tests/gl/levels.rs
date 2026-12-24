use glow::HasContext;
use zelazo_gpu::gl::{GlLevel, GlTimer};
use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, MemoryAssets, NoAssets, Op, Rgba8Image};
use zelazo_theme::Color;

use crate::fixture::{Bench, at, benches, fill};

/// One-pixel black and white stripes: drawn shrunk without levels, a box shows whichever stripes it lands on.
fn stripes(width: u32, height: u32) -> Rgba8Image {
    let data = (0..width * height)
        .flat_map(|at| {
            let value = if (at % width).is_multiple_of(2) { 255 } else { 0 };
            [value, value, value, 255]
        })
        .collect();
    Rgba8Image { width, height, data }
}

#[test]
fn an_image_drawn_shrunk_is_sampled_from_its_level_as_the_reference_does() {
    let assets = MemoryAssets::default().with("stripes", stripes(256, 192));
    let shrunk = |key: &str, rect| {
        let op = Op::Image {
            rect,
            source: "stripes".to_owned(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        };
        at(key, None, op)
    };
    let scene = DisplayList::from_iter(vec![
        shrunk("eighth", Rect::new(8.0, 8.0, 32.0, 24.0)),
        shrunk("half", Rect::new(50.0, 8.0, 100.0, 70.0)),
        shrunk("quarter", Rect::new(10.5, 90.25, 60.0, 45.0)),
    ]);
    for mut bench in benches() {
        let (result, _) = bench.against(&scene, &assets, 2);
        assert!(
            result.percent() < 0.5 && result.max_delta <= 8,
            "{:?}: {result:?}",
            bench.level()
        );
        let (drawn, _) = bench.draw(&scene, &assets);
        for (x, y) in [(20, 20), (100, 40), (40, 110)] {
            let [red, ..] = drawn.pixel(x, y).expect("a pixel inside");
            assert!(
                red.abs_diff(128) <= 8,
                "{:?}: grey at {x},{y}, not {red}",
                bench.level()
            );
        }
    }
}

#[test]
fn the_gpu_time_of_a_frame_comes_back_where_the_context_can_time() {
    let scene = DisplayList::from_iter(vec![fill(
        "box",
        Rect::new(10.0, 10.0, 100.0, 60.0),
        8.0,
        Color::rgb(200, 60, 40),
    )]);
    for mut bench in benches() {
        let level = bench.level();
        let Some(mut timer) = GlTimer::new(bench.context.gl(), level) else {
            assert_ne!(level, GlLevel::Desktop, "OpenGL 3.3 always has time queries");
            continue;
        };
        let frame = |bench: &mut Bench, timer: &mut GlTimer| {
            let timing = timer.begin(bench.context.gl()).expect("a free query");
            bench.draw(&scene, &NoAssets);
            timer.end(bench.context.gl(), timing);
            // SAFETY: the context is current on this thread.
            unsafe { bench.context.gl().finish() };
            timer.latest_us(bench.context.gl())
        };
        assert_eq!(
            frame(&mut bench, &mut timer),
            None,
            "{}: the first frame is not used",
            level.name()
        );
        // A frame that failed half way leaves its query running; the next frame ends it unused.
        drop(timer.begin(bench.context.gl()).expect("a free query"));
        for _ in 0..3 {
            let measured = frame(&mut bench, &mut timer).expect("the query finished");
            assert!(measured < 1_000_000, "{}: {measured} us for one box", level.name());
        }
    }
}

/// More pixels along one side than a texture of any of today's GPUs holds.
const TOO_LONG: u32 = 40_000;

fn long_red() -> Rgba8Image {
    Rgba8Image {
        width: TOO_LONG,
        height: 2,
        data: [200, 0, 0, 255].repeat(TOO_LONG as usize * 2),
    }
}

#[test]
fn a_picture_longer_than_a_texture_is_drawn_with_fewer_pixels_and_not_left_out() {
    let assets = MemoryAssets::default().with("long", long_red());
    for sampling in [zelazo_ir::Sampling::Linear, zelazo_ir::Sampling::Nearest] {
        let op = Op::Image {
            rect: Rect::new(10.0, 10.0, 100.0, 40.0),
            source: "long".to_owned(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: Color::white(),
            sampling,
        };
        let scene = DisplayList::from_iter(vec![at("long", None, op)]);
        for mut bench in benches() {
            let (drawn, _) = bench.draw(&scene, &assets);
            assert_eq!(
                drawn.pixel(60, 30),
                Some([200, 0, 0, 255]),
                "{:?}, {sampling:?}",
                bench.level()
            );
        }
    }
}
