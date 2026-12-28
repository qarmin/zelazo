//! Filled polygons (ear-clipped triangles, antialiased only on the outline) and gradients on the GPU against the CPU
//! reference. Needs a graphics adapter (lavapipe is enough); `ZELAZO_NO_GPU=1` says there is none.

use zelazo_gpu::{Gpu, OffscreenTarget, SceneRenderer, read_pixels, wgpu};
use zelazo_ir::{GradientShape, LineCap, NodeKey};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, compare};
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Part, polyline_bounds};
use zelazo_text::SharedText;
use zelazo_theme::Color;

const SIZE: (u32, u32) = (240, 160);
const BACKGROUND: Color = Color::rgb(24, 26, 32);

fn polygon(key: &str, points: Vec<[f32; 2]>, color: Color, clip: Option<Rect>) -> Command {
    Command::new(
        NodeKey::new(key),
        Part::Fill,
        clip,
        Op::Polygon {
            rect: polyline_bounds(&points, 0.0),
            points,
            color,
        },
    )
}

#[test]
fn polygons_on_the_gpu_match_the_reference_without_seams_between_triangles() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    // An area under a wave, as an area chart draws it: concave, with many triangles meeting on diagonals.
    let mut area: Vec<[f32; 2]> = (0..=20)
        .map(|i| [10.0 + i as f32 * 10.0, 60.0 + 20.0 * (i as f32 / 2.5).sin()])
        .collect();
    area.extend([[210.0, 100.0], [10.0, 100.0]]);
    let list = DisplayList::from_iter(vec![
        polygon("area", area, Color::rgba(0, 229, 255, 160), None),
        polygon(
            "square",
            vec![[10.0, 110.0], [50.0, 110.0], [50.0, 150.0], [10.0, 150.0]],
            Color::rgb(255, 210, 63),
            None,
        ),
        polygon(
            "l-shape",
            vec![
                [70.0, 110.0],
                [80.5, 110.0],
                [80.5, 140.0],
                [120.0, 140.0],
                [120.0, 150.0],
                [70.0, 150.0],
            ],
            Color::rgb(61, 255, 154),
            None,
        ),
        polygon(
            "clipped",
            vec![[140.0, 105.0], [235.0, 120.0], [150.0, 158.0]],
            Color::rgb(255, 43, 214),
            Some(Rect::new(140.0, 100.0, 60.0, 60.0)),
        ),
    ]);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, &NoAssets, SIZE, BACKGROUND);
    assert_eq!(
        stats.instances,
        21 + 2 + 4 + 1,
        "a quad per triangle, n - 2 for n corners"
    );
    assert_eq!(stats.draw_calls, 1);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let drawn = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    let reference = CpuRenderer::new(text)
        .render(&list, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("a reference frame");
    let result = compare(&reference.frame, &drawn, 24).expect("equal sizes");
    // Only the outline differs: the distance to the nearest edge against the CPU renderer's coverage, worst at sharp corners.
    assert!(result.percent() == 0.0 && result.max_delta <= 24, "{result:?}");
    // Inside the shapes every pixel is the reference's, up to rounding of the blend: a seam along a diagonal would show.
    for (x, y) in [
        (30, 130),
        (20, 115),
        (45, 145),
        (75, 145),
        (100, 145),
        (60, 95),
        (150, 90),
    ] {
        let (gpu, cpu) = (drawn.pixel(x, y).unwrap(), reference.frame.pixel(x, y).unwrap());
        assert!(
            gpu.iter().zip(cpu).all(|(g, c)| g.abs_diff(c) <= 1),
            "at {x},{y}: {gpu:?} against {cpu:?}"
        );
    }
    assert_eq!(
        drawn.pixel(220, 125),
        reference.frame.pixel(220, 125),
        "the clip keeps it out"
    );
}

fn gradient(key: &str, rect: Rect, radius: f32, stops: &[Color], angle: f32) -> Command {
    shaded(key, rect, radius, stops, (angle, GradientShape::Linear))
}

fn shaded(key: &str, rect: Rect, radius: f32, stops: &[Color], (angle, shape): (f32, GradientShape)) -> Command {
    Command::new(
        NodeKey::new(key),
        Part::Content,
        None,
        Op::Gradient {
            rect,
            radii: zelazo_scene::Radii::all(radius),
            stops: stops.to_vec(),
            angle,
            shape,
        },
    )
}

#[test]
fn gradients_on_the_gpu_match_the_reference() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    // The square of a color picker: white to the hue across, then clear to black down over it.
    let square = Rect::new(10.0, 10.0, 120.0, 120.0);
    let list = DisplayList::from_iter(vec![
        gradient(
            "hue",
            square,
            6.0,
            &[Color::rgb(255, 255, 255), Color::rgb(255, 0, 64)],
            0.0,
        ),
        gradient(
            "shade",
            square,
            6.0,
            &[Color::rgba(0, 0, 0, 0), Color::rgb(0, 0, 0)],
            90.0,
        ),
        gradient(
            "strip",
            Rect::new(150.0, 10.5, 80.0, 20.0),
            0.0,
            &[Color::rgba(0, 229, 255, 40), Color::rgb(255, 210, 63)],
            0.0,
        ),
        // Four stops at an angle: three stretches whose borders run across the box diagonally.
        gradient(
            "rainbow",
            Rect::new(150.0, 50.0, 80.0, 100.0),
            12.0,
            &[
                Color::rgb(255, 43, 214),
                Color::rgb(0, 229, 255),
                Color::rgb(61, 255, 154),
                Color::rgb(255, 210, 63),
            ],
            30.0,
        ),
        // A glow: from the centre out to the corners, through three stops.
        shaded(
            "glow",
            Rect::new(10.0, 135.0, 120.0, 24.0),
            0.0,
            &[
                Color::rgb(255, 255, 255),
                Color::rgb(255, 43, 214),
                Color::rgba(5, 1, 15, 0),
            ],
            (0.0, GradientShape::Radial),
        ),
    ]);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, &NoAssets, SIZE, BACKGROUND);
    assert_eq!(
        (stats.instances, stats.draw_calls),
        (3 + 3 + 2, 1),
        "a quad per stretch"
    );
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let drawn = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    let reference = CpuRenderer::new(text)
        .render(&list, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("a reference frame");
    let result = compare(&reference.frame, &drawn, 3).expect("equal sizes");
    // Within 3 levels everywhere but antialiased pixels of the rounded corners: no seam between stretches.
    assert!(result.percent() < 0.3 && result.max_delta <= 32, "{result:?}");
    for (x, y) in [(190, 100), (160, 75), (220, 125)] {
        let (gpu, cpu) = (drawn.pixel(x, y).unwrap(), reference.frame.pixel(x, y).unwrap());
        assert!(
            gpu.iter().zip(cpu).all(|(g, c)| g.abs_diff(c) <= 3),
            "at {x},{y}: {gpu:?} against {cpu:?}"
        );
    }
}

#[test]
fn a_conic_gradient_on_the_gpu_matches_the_reference() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let hues = [
        Color::rgb(255, 0, 0),
        Color::rgb(255, 255, 0),
        Color::rgb(0, 255, 0),
        Color::rgb(0, 255, 255),
        Color::rgb(0, 0, 255),
        Color::rgb(255, 0, 255),
        Color::rgb(255, 0, 0),
    ];
    let list = DisplayList::from_iter(vec![
        // A color wheel from straight up, the last stop meeting the first there.
        shaded(
            "wheel",
            Rect::new(10.0, 10.0, 140.0, 140.0),
            70.0,
            &hues,
            (270.0, GradientShape::Conic),
        ),
        // A dial from the right through three stops, with a seam where the last meets the first.
        shaded(
            "dial",
            Rect::new(160.0, 20.0, 70.0, 120.0),
            8.0,
            &[
                Color::rgba(0, 229, 255, 60),
                Color::rgb(255, 210, 63),
                Color::rgb(255, 43, 214),
            ],
            (0.0, GradientShape::Conic),
        ),
    ]);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, &NoAssets, SIZE, BACKGROUND);
    assert_eq!(stats.instances, 6 + 2, "a quad per stretch");
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let drawn = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    let reference = CpuRenderer::new(text)
        .render(&list, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("a reference frame");
    let result = compare(&reference.frame, &drawn, 3).expect("equal sizes");
    // Within 3 levels everywhere but antialiased pixels of the round edges, the seams included.
    assert!(result.percent() < 1.5 && result.max_delta <= 48, "{result:?}");
    for (x, y, what) in [
        (130, 80, "right: past a third of the way from the top"),
        (80, 25, "top: red"),
        (80, 135, "bottom"),
    ] {
        let (gpu, cpu) = (drawn.pixel(x, y).unwrap(), reference.frame.pixel(x, y).unwrap());
        assert!(
            gpu.iter().zip(cpu).all(|(g, c)| g.abs_diff(c) <= 3),
            "{what} at {x},{y}: {gpu:?} against {cpu:?}"
        );
    }
    assert_eq!(
        drawn.pixel(80, 25).map(|[r, g, b, _]| (r > 240, g < 30, b < 30)),
        Some((true, true, true))
    );
}

fn at(key: &str, part: Part, op: Op) -> Command {
    Command::new(NodeKey::new(key), part, None, op)
}

fn line(key: &str, points: Vec<[f32; 2]>, width: f32, cap: LineCap, dash: Option<[f32; 2]>, closed: bool) -> Command {
    let op = Op::Polyline {
        rect: polyline_bounds(&points, width),
        points,
        width,
        closed,
        breaks: Vec::new(),
        cap,
        dash,
        color: Color::rgb(255, 210, 63),
        turning: None,
    };
    at(key, Part::Content, op)
}

/// One line of two strokes with the pen lifted between them, as a check mark is.
fn two_strokes(key: &str, strokes: [[[f32; 2]; 2]; 2], width: f32) -> Command {
    let points: Vec<[f32; 2]> = strokes.into_iter().flatten().collect();
    let op = Op::Polyline {
        rect: polyline_bounds(&points, width),
        points,
        width,
        closed: false,
        breaks: vec![2],
        cap: LineCap::Butt,
        dash: None,
        color: Color::rgb(255, 210, 63),
        turning: None,
    };
    at(key, Part::Content, op)
}

#[test]
fn square_and_four_corners_wide_borders_dashes_and_cut_ends_on_the_gpu_match_the_reference() {
    use zelazo_scene::Radii;

    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let cyan = Color::rgb(0, 229, 255);
    let joined = |key: &str, (x, y): (f32, f32), radii: zelazo_scene::Radii| {
        let rect = Rect::new(x, y, 50.0, 30.0);
        [
            at(
                key,
                Part::Fill,
                Op::Fill {
                    rect,
                    radii,
                    color: Color::rgb(40, 60, 90),
                },
            ),
            at(
                key,
                Part::Border,
                Op::Stroke {
                    rect,
                    radii,
                    width: 2.5,
                    color: cyan,
                },
            ),
        ]
    };
    let mut commands: Vec<Command> = [
        joined("left", (10.0, 10.0), Radii::only(10.0, [true, false, false, true])),
        joined("middle", (60.0, 10.0), Radii::ZERO),
        joined("right", (110.0, 10.0), Radii::only(10.0, [false, true, true, false])),
        joined("one", (170.0, 10.0), Radii::only(10.0, [false, true, false, true])),
        joined("four", (175.0, 48.0), Radii::new([14.0, 4.0, 0.0, 9.0])),
    ]
    .into_iter()
    .flatten()
    .collect();
    commands.push(at(
        "shade",
        Part::Content,
        Op::Gradient {
            rect: Rect::new(10.0, 50.0, 60.0, 30.0),
            radii: zelazo_scene::Radii::only(12.0, [false, false, true, true]),
            stops: vec![Color::rgb(255, 43, 214), cyan, Color::rgb(61, 255, 154)],
            angle: 20.0,
            shape: GradientShape::Linear,
        },
    ));
    // A ring: a border on a box as round as it gets.
    commands.push(at(
        "ring",
        Part::Border,
        Op::Stroke {
            rect: Rect::new(80.0, 50.0, 30.0, 30.0),
            radii: zelazo_scene::Radii::all(15.0),
            width: 4.0,
            color: cyan,
        },
    ));
    let arc = zelazo_ir::arc_points([150.0, 65.0], 14.0, -90.0, 250.0);
    commands.extend([
        line("arc", arc, 3.0, LineCap::Butt, None, false),
        line(
            "flat",
            vec![[10.5, 95.5], [110.5, 95.5]],
            6.0,
            LineCap::Butt,
            None,
            false,
        ),
        line(
            "dashed",
            vec![[10.0, 110.0], [230.0, 110.0]],
            2.0,
            LineCap::Butt,
            Some([6.0, 4.0]),
            false,
        ),
        line(
            "slanted",
            vec![[10.0, 120.0], [120.0, 150.0]],
            3.0,
            LineCap::Butt,
            Some([9.0, 5.0]),
            false,
        ),
        line(
            "dotted",
            vec![[130.0, 125.0], [230.0, 125.0]],
            4.0,
            LineCap::Round,
            Some([0.01, 8.0]),
            false,
        ),
        line(
            "around",
            vec![[140.0, 135.0], [230.0, 135.0], [230.0, 155.0], [140.0, 155.0]],
            2.0,
            LineCap::Butt,
            Some([14.0, 6.0]),
            true,
        ),
        // An arrow: the line turns back on itself at the tip, where a dash may start or end.
        line(
            "arrow",
            vec![
                [80.0, 100.0],
                [128.0, 88.0],
                [111.0, 84.0],
                [128.0, 88.0],
                [115.0, 100.0],
            ],
            2.0,
            LineCap::Butt,
            Some([3.0, 3.0]),
            false,
        ),
        // Dashes along a curve: many short segments, some joints a fraction of a pixel from where a dash is cut.
        Command::new(
            NodeKey::new("dashed-circle"),
            Part::Content,
            None,
            Op::Polyline {
                rect: Rect::new(20.0, 85.0, 50.0, 50.0),
                points: zelazo_ir::arc_points([44.0, 109.0], 22.0, 0.0, 360.0),
                width: 2.0,
                closed: true,
                breaks: Vec::new(),
                cap: LineCap::Butt,
                dash: Some([6.0, 4.0]),
                color: Color::rgb(0, 229, 255),
                turning: None,
            },
        ),
        line(
            "bent",
            vec![[180.0, 50.0], [200.0, 80.0], [220.0, 50.0]],
            5.0,
            LineCap::Butt,
            None,
            false,
        ),
        two_strokes(
            "check",
            [[[230.0, 60.0], [236.0, 66.0]], [[234.0, 66.0], [246.0, 52.0]]],
            3.0,
        ),
    ]);
    let list = DisplayList::from_iter(commands);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, &NoAssets, SIZE, BACKGROUND);
    assert_eq!(stats.draw_calls, 1);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let drawn = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    let reference = CpuRenderer::new(text)
        .render(&list, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("a reference frame");
    if std::env::var_os("ZELAZO_KEEP_SHOTS").is_some() {
        reference
            .frame
            .save_png("../../tmp/shapes_cpu.png".as_ref())
            .expect("a file");
        drawn.save_png("../../tmp/shapes_gpu.png".as_ref()).expect("a file");
    }
    let result = compare(&reference.frame, &drawn, 24).expect("equal sizes");
    // Only edge pixels differ: the borders' distance field against the CPU renderer's coverage, and the lines' joints.
    assert!(result.percent() < 0.5 && result.max_delta <= 80, "{result:?}");
    // The square corners are the border's color to the last pixel, the round ones are cut, on both.
    for (x, y, square) in [
        (59, 10, true),
        (10, 10, false),
        (159, 39, false),
        (170, 10, true),
        (219, 39, true),
    ] {
        let (gpu, cpu) = (drawn.pixel(x, y).unwrap(), reference.frame.pixel(x, y).unwrap());
        assert_eq!(gpu, cpu, "at {x},{y}");
        assert_eq!(gpu == [0, 229, 255, 255], square, "at {x},{y}: {gpu:?}");
    }
}
