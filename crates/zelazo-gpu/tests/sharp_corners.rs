//! Narrow slices of a pie on every GPU renderer: a tip ends where the reference ends it. Needs a graphics adapter and
//! EGL (Mesa's llvmpipe is enough for both); `ZELAZO_NO_GPU=1` says there is none.

use zelazo_gpu::verify::{Backend, Check, Drawing, Offscreen, Verdict};
use zelazo_ir::NodeKey;
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Part, polyline_bounds};
use zelazo_text::SharedText;
use zelazo_theme::Color;

const SIZE: (u32, u32) = (200, 120);
const TIP: [f32; 2] = [60.3, 60.6];
const RADIUS: f32 = 50.0;

/// A slice `degrees` wide that starts `from` degrees clockwise from the right, its arc in steps of three degrees.
fn slice(from: f32, degrees: f32) -> DisplayList {
    let steps = (degrees / 3.0).ceil().max(1.0) as u8;
    let mut points: Vec<[f32; 2]> = (0..=steps)
        .map(|step| {
            let angle = (from + degrees * f32::from(step) / f32::from(steps)).to_radians();
            [TIP[0] + RADIUS * angle.cos(), TIP[1] + RADIUS * angle.sin()]
        })
        .collect();
    points.push(TIP);
    let op = Op::Polygon {
        rect: polyline_bounds(&points, 0.0),
        points,
        color: Color::rgb(255, 255, 255),
    };
    std::iter::once(Command::new(NodeKey::new("slice"), Part::Fill, None, op)).collect()
}

/// Light in the picture, in whole pixels.
fn ink(verdict: &Verdict) -> (f32, f32) {
    let sum = |frame: &zelazo_raster_cpu::Frame| {
        let light = frame.data().as_chunks::<4>().0.iter().map(|pixel| f32::from(pixel[0]));
        light.sum::<f32>() / 255.0
    };
    (sum(&verdict.expected), sum(&verdict.drawn))
}

fn check(backend: Backend) {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let text = SharedText::new();
    let mut cpu = Offscreen::new(Backend::Cpu, text.clone()).expect("the CPU renderer");
    let mut gpu = Offscreen::new(backend, text).expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let mut wrong = Vec::new();
    for degrees in [1.0, 2.0, 5.0, 12.0, 18.0, 40.0, 75.0] {
        for from in [0.0, 20.0, 45.0, 100.0, 233.0] {
            let list = slice(from, degrees);
            let drawing = Drawing {
                list: &list,
                assets: &NoAssets,
                size: SIZE,
                background: Color::rgb(0, 0, 0),
            };
            let reference = cpu.draw(drawing, None).expect("a frame");
            let verdict = gpu.check(Check::Reference, drawing, &reference).expect("a verdict");
            let (expected, drawn) = ink(&verdict);
            // Along a slanted edge the ramp of coverage is a little wider than the share of the pixel the edge cuts.
            if (drawn - expected).abs() > 3.1 + expected * 0.01 {
                wrong.push(format!(
                    "{degrees} degrees from {from}: {expected:.1} pixels of ink expected, {drawn:.1} drawn, {verdict}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_narrow_slice_has_the_ink_of_the_reference_on_wgpu() {
    check(Backend::Wgpu);
}

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[test]
fn a_narrow_slice_has_the_ink_of_the_reference_on_opengl() {
    for backend in [Backend::Gles3, Backend::Gl, Backend::Gles2] {
        check(backend);
    }
}
