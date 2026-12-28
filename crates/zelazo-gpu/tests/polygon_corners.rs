//! Every corner of a filled polygon on every GPU renderer covers what it covers in the reference, however the polygon is
//! parted into triangles there. Needs a graphics adapter and EGL (Mesa's llvmpipe is enough for both);
//! `ZELAZO_NO_GPU=1` says there is none.

use zelazo_gpu::verify::{Backend, Drawing, Offscreen};
use zelazo_ir::NodeKey;
use zelazo_raster_cpu::compare;
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Part, polyline_bounds};
use zelazo_text::SharedText;
use zelazo_theme::Color;

const SIZE: (u32, u32) = (220, 220);
const CENTRE: [f32; 2] = [110.3, 109.6];
/// Exactly in the middle of a pixel, on every diagonal that leaves a corner there: noise in the shader's sums (a graphics card
/// that fuses them, not llvmpipe or WARP) must not give the pixel to two triangles or to none.
const PIXEL_CENTRE: [f32; 2] = [110.5, 109.5];
/// A slanted edge alone is up to a tenth of a pixel (25) off: its coverage is a ramp, not the share it cuts.
const CLOSE: u8 = 44;
/// For a single pixel of a shape: a diagonal that leaves a corner close beside an edge may still hide the edge from it.
const MAX_DELTA: u16 = 64;

type Points = Vec<[f32; 2]>;

fn at(degrees: f32, radius: f32) -> [f32; 2] {
    let (y, x) = degrees.to_radians().sin_cos();
    [CENTRE[0] + radius * x, CENTRE[1] + radius * y]
}

/// In steps of 3 pixels along the arc, as the charts draw it, or `coarse` ones.
fn slice(from: f32, degrees: f32, hole: f32, coarse: bool) -> Points {
    let steps = (degrees / if coarse { 5.0 } else { 1.7 }).ceil() as u8;
    let arc =
        |radius: f32| (0..=steps).map(move |step| at(from + degrees * f32::from(step) / f32::from(steps), radius));
    let mut points: Points = arc(100.0).collect();
    if hole > 0.0 {
        points.extend(arc(hole).collect::<Points>().into_iter().rev());
    } else {
        points.push(CENTRE);
    }
    points
}

fn star(tips: u8, inner: f32, turned: f32) -> Points {
    (0..2 * tips)
        .map(|corner| {
            let radius = if corner % 2 == 0 { 100.0 } else { inner };
            at(turned + 180.0 * f32::from(corner) / f32::from(tips), radius)
        })
        .collect()
}

fn turned(points: &[[f32; 2]], degrees: f32) -> Points {
    points
        .iter()
        .map(|&[x, y]| at(y.atan2(x).to_degrees() + degrees, x.hypot(y)))
        .collect()
}

fn shapes() -> Vec<(String, Points)> {
    let mut shapes = Vec::new();
    let stairs = [
        [-70.0, -70.0],
        [-20.0, -70.0],
        [-20.0, -20.0],
        [30.0, -20.0],
        [30.0, 30.0],
        [70.0, 30.0],
        [70.0, 70.0],
        [-70.0, 70.0],
    ];
    for from in [0.0_f32, 13.0, 45.0, 77.0, 120.0] {
        for degrees in [3.0, 9.0, 17.0, 40.0, 60.0, 90.0, 95.0, 130.0, 170.0, 208.0, 300.0] {
            for coarse in [false, true] {
                let name = format!("{degrees} from {from}, coarse {coarse}");
                let plain = slice(from, degrees, 0.0, coarse);
                let mut tip_on_pixel = plain.clone();
                if let Some(tip) = tip_on_pixel.last_mut() {
                    *tip = PIXEL_CENTRE;
                }
                shapes.push((format!("slice {name}"), plain));
                shapes.push((format!("slice with its tip on a pixel's centre {name}"), tip_on_pixel));
                shapes.push((format!("ring {name}"), slice(from, degrees, 60.0, coarse)));
            }
        }
        for step in [2.0, 9.0] {
            let arc = (0..=20_u8).map(|corner| at(from + step * f32::from(corner), 90.0));
            let hill = arc.chain([at(from + 270.0, 60.0)]).collect();
            shapes.push((format!("hill from {from}, step {step}"), hill));
        }
        shapes.push((format!("star from {from}"), star(5, 45.0, from)));
        shapes.push((format!("blunt star from {from}"), star(8, 80.0, from)));
        shapes.push((format!("stairs turned {from}"), turned(&stairs, from)));
    }
    let wave = |x: u8| 90.0 + 40.0 * (f32::from(x) * 1.7).sin();
    let mut area: Points = (0..20).map(|x| [10.0 + f32::from(x) * 10.3, wave(x)]).collect();
    area.extend([[205.7, 200.0], [10.0, 200.0]]);
    shapes.push(("area".to_owned(), area));
    let mut state = 0x2545_F491_u32;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state % 10_000) as f32 / 10_000.0
    };
    for round in 0..60 {
        let corners = 3 + (next() * 24.0) as u8;
        let any = (0..corners).map(|corner| {
            let turn = (f32::from(corner) + 0.6 * next()) * 360.0 / f32::from(corners);
            at(turn, 40.0 + 65.0 * next())
        });
        shapes.push((format!("random {round}"), any.collect()));
        let step = 200.0 / f32::from(corners);
        let mut area: Points = (0..=corners)
            .map(|x| [10.0 + f32::from(x) * step, 30.0 + 120.0 * next()])
            .collect();
        area.extend([[210.0, 200.0], [10.0, 200.0]]);
        shapes.push((format!("random area {round}"), area));
    }
    shapes
}

fn check(backend: Backend) {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let text = SharedText::new();
    let mut cpu = Offscreen::new(Backend::Cpu, text.clone()).expect("the CPU renderer");
    let mut gpu = Offscreen::new(backend, text).expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let mut wrong = Vec::new();
    for (name, points) in shapes() {
        for reversed in [false, true] {
            let mut points = points.clone();
            if reversed {
                points.reverse();
            }
            let op = Op::Polygon {
                rect: polyline_bounds(&points, 0.0),
                points,
                color: Color::rgb(255, 255, 255),
            };
            let list: DisplayList =
                std::iter::once(Command::new(NodeKey::new("shape"), Part::Fill, None, op)).collect();
            let drawing = Drawing {
                list: &list,
                assets: &NoAssets,
                size: SIZE,
                background: Color::rgb(0, 0, 0),
            };
            let reference = cpu.draw(drawing, None).expect("a frame");
            let drawn = gpu.draw(drawing, None).expect("a frame");
            let result = compare(&reference, &drawn, CLOSE).expect("equal sizes");
            if result.differing > 1 || result.max_delta > MAX_DELTA {
                wrong.push(format!("{name}, reversed {reversed}: {result:?}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{backend:?}: {} shapes\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn corners_are_covered_as_in_the_reference_on_wgpu() {
    check(Backend::Wgpu);
}

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[test]
fn corners_are_covered_as_in_the_reference_on_opengl() {
    for backend in [Backend::Gles3, Backend::Gl, Backend::Gles2] {
        check(backend);
    }
}
