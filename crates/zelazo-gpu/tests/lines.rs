//! Lines on the GPU (one capsule per segment) against the CPU reference (the same capsules' coverage).
//! Needs a graphics adapter (lavapipe is enough); `ZELAZO_NO_GPU=1` says there is none.

use zelazo_gpu::{Gpu, OffscreenTarget, SceneRenderer, read_pixels, wgpu};
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, compare};
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Part, polyline_bounds};
use zelazo_text::SharedText;
use zelazo_theme::Color;

const SIZE: (u32, u32) = (240, 160);
const BACKGROUND: Color = Color::rgb(24, 26, 32);

fn line(key: &str, points: Vec<[f32; 2]>, width: f32, closed: bool, color: Color, clip: Option<Rect>) -> Command {
    Command::new(
        NodeKey::new(key),
        Part::Content,
        clip,
        Op::Polyline {
            cap: zelazo_ir::LineCap::Round,
            dash: None,
            rect: polyline_bounds(&points, width),
            points,
            width,
            closed,
            breaks: Vec::new(),
            turning: None,
            color,
        },
    )
}

#[test]
fn lines_on_the_gpu_are_close_to_the_reference_and_cost_one_quad_per_segment() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let zigzag: Vec<[f32; 2]> = (0..12)
        .map(|i| [10.0 + i as f32 * 18.0, if i % 2 == 0 { 120.0 } else { 90.0 }])
        .collect();
    let list = DisplayList::from_iter(vec![
        line(
            "flat",
            vec![[10.0, 20.0], [200.0, 20.0]],
            2.0,
            false,
            Color::rgb(0, 229, 255),
            None,
        ),
        line(
            "slope",
            vec![[10.5, 40.25], [180.0, 75.0]],
            3.0,
            false,
            Color::rgb(255, 43, 214),
            None,
        ),
        line("zigzag", zigzag, 2.5, false, Color::rgba(61, 255, 154, 140), None),
        line(
            "triangle",
            vec![[200.0, 100.0], [230.0, 150.0], [170.0, 150.0]],
            1.5,
            true,
            Color::rgb(255, 210, 63),
            None,
        ),
        line("dot", vec![[220.0, 30.0]], 8.0, false, Color::rgb(236, 233, 255), None),
        line(
            "clipped",
            vec![[0.0, 155.0], [240.0, 130.0]],
            4.0,
            false,
            Color::rgb(255, 77, 122),
            Some(Rect::new(60.0, 0.0, 100.0, 160.0)),
        ),
    ]);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, &NoAssets, SIZE, BACKGROUND);
    assert_eq!(
        stats.instances,
        1 + 1 + 11 + 3 + 1 + 1,
        "one quad per segment, one for the dot"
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
    // A segment is topped up over the one before it to the larger of their coverages, as the reference covers a
    // line; only the joint that closes the triangle, where the last segment also overlaps the first, blends twice.
    let closing_joint = result.bounds.is_none_or(|joint| {
        let (right, bottom) = (joint.x + joint.width as i32, joint.y + joint.height as i32);
        (195..=205).contains(&joint.x) && (95..=105).contains(&joint.y) && right <= 206 && bottom <= 106
    });
    assert!(result.differing <= 4 && closing_joint, "{result:?}");
    let outside = drawn.pixel(30, 150);
    assert_eq!(outside, reference.frame.pixel(30, 150), "the clip keeps the line out");
}

/// The ink of the frame's pixels inside `area` over the background, in the line's own units (one for each pixel
/// the white line covers fully).
fn ink(frame: &Frame, area: Rect) -> f32 {
    let mut sum = 0.0;
    for y in area.y as u32..area.bottom() as u32 {
        for x in area.x as u32..area.right() as u32 {
            let pixel = frame.pixel(x, y).expect("a pixel inside the frame");
            sum += f32::from(pixel[1] - BACKGROUND.g) / f32::from(255 - BACKGROUND.g);
        }
    }
    sum
}

#[test]
fn thin_lines_leave_the_same_ink_at_any_angle_on_both_renderers() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let white = Color::rgb(255, 255, 255);
    // Per width and angle a box of four lines 30 long, cut square, a quarter of a pixel further across the pixel
    // grid each: sampling a one pixel ramp at pixel centres gains or loses a little ink by where the line lies.
    let mut commands = Vec::new();
    let mut boxes = Vec::new();
    for (row, width) in [0.5_f32, 1.0, 2.0].into_iter().enumerate() {
        let top = 3.0 + row as f32 * 52.0;
        for (column, degrees) in [90.0_f32, 45.0, 30.0].into_iter().enumerate() {
            let left = 3.0 + column as f32 * 78.0;
            let (sin, cos) = degrees.to_radians().sin_cos();
            for copy in 0..4 {
                let middle = [left + 15.0 + copy as f32 * 6.25, top + 25.0];
                let mut line = line(
                    &format!("line-{row}-{column}-{copy}"),
                    vec![
                        [middle[0] - 15.0 * cos, middle[1] - 15.0 * sin],
                        [middle[0] + 15.0 * cos, middle[1] + 15.0 * sin],
                    ],
                    width,
                    false,
                    white,
                    None,
                );
                if let Op::Polyline { cap, .. } = &mut line.op {
                    *cap = zelazo_ir::LineCap::Butt;
                }
                commands.push(line);
            }
            boxes.push((width, degrees, Rect::new(left, top, 76.0, 50.0)));
        }
    }
    let list = DisplayList::from_iter(commands);
    renderer.prepare(&gpu.device, &gpu.queue, &list, &NoAssets, SIZE, BACKGROUND);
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
    for (name, frame) in [("cpu", &reference.frame), ("gpu", &drawn)] {
        for &(width, degrees, area) in &boxes {
            let ink = ink(frame, area);
            let expected = 4.0 * 30.0 * width;
            assert!(
                (ink - expected).abs() < expected * 0.03,
                "{name}: a line {width} wide at {degrees} degrees left {ink} of ink instead of {expected}"
            );
        }
    }
    let result = compare(&reference.frame, &drawn, 2).expect("equal sizes");
    assert!(result.differing == 0 && result.max_delta <= 2, "{result:?}");
}
