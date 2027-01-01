//! The same scene at every SIMD level the machine has: the levels without fused multiply-add must give the same bytes
//! as the reference (`EXTERNAL_DEPS.md` `vello_cpu`), the fused ones only a level of difference in a few pixels.

use zelazo_ir::GradientShape;
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, SimdLevel};
use zelazo_scene::{DisplayList, NoAssets, Op, Part, Radii};
use zelazo_text::SharedText;
use zelazo_theme::{Color, TextCoverage, TextRaster, Theme};

use crate::command;

const SIZE: (u32, u32) = (320, 200);

fn scene() -> DisplayList {
    let typography = Theme::dark().typography.get("body").cloned().expect("body style");
    let mut commands = Vec::new();
    for index in 0..48_u32 {
        let (column, row) = (index % 8, index / 8);
        let rect = Rect::new(
            3.3 + column as f32 * 39.7,
            4.1 + row as f32 * 28.3,
            33.0 + (index % 3) as f32 * 0.37,
            22.0 + (index % 5) as f32 * 0.41,
        );
        let shade = (index * 37 % 200) as u8 + 40;
        commands.push(command(
            Part::Fill,
            None,
            Op::Fill {
                rect,
                radii: Radii::all(3.0 + (index % 4) as f32 * 2.0),
                color: Color::rgba(shade, 255 - shade, 120, 200),
            },
        ));
        commands.push(command(
            Part::Border,
            None,
            Op::Stroke {
                rect,
                radii: Radii::all(3.0 + (index % 4) as f32 * 2.0),
                width: 1.0 + (index % 2) as f32,
                color: Color::rgb(shade, 90, 255 - shade),
            },
        ));
    }
    for (index, coverage) in [TextCoverage::Linear, TextCoverage::Fuller].into_iter().enumerate() {
        commands.push(command(
            Part::Content,
            None,
            Op::Text {
                ink: None,
                wrap: None,
                raster: TextRaster {
                    coverage,
                    ..TextRaster::PLAIN
                },
                placement: zelazo_ir::TextPlacement::default(),
                rect: Rect::new(10.0, 150.0 + index as f32 * 22.0, 300.0, 20.0),
                text: "Hamburgefonstiv, shadows and borders".into(),
                typography: typography.clone(),
                color: Color::rgb(230, 235, 240),
                spans: Vec::new(),
                decoration: zelazo_ir::TextDecoration::NONE,
            },
        ));
    }
    for (index, shape) in [GradientShape::Linear, GradientShape::Radial, GradientShape::Conic]
        .into_iter()
        .enumerate()
    {
        commands.push(command(
            Part::Fill,
            None,
            Op::Gradient {
                rect: Rect::new(10.0 + index as f32 * 100.0, 120.0, 90.0, 24.0),
                radii: Radii::all(5.0),
                stops: vec![
                    Color::rgb(220, 40, 40),
                    Color::rgb(240, 220, 60),
                    Color::rgb(40, 60, 220),
                ],
                angle: 30.0,
                shape,
            },
        ));
    }
    DisplayList::from_iter(commands)
}

/// The 1 px rings of 60 rounded boxes the `vello_cpu` spike found a pixel at the fused levels in.
fn rings() -> DisplayList {
    const PALETTE: [[u8; 3]; 6] = [
        [220, 60, 50],
        [40, 120, 200],
        [60, 170, 90],
        [230, 170, 30],
        [140, 80, 190],
        [30, 30, 30],
    ];
    let jitter = |n: u32, m: f32| (n as f32 * 0.37 + m).fract();
    DisplayList::from_iter((0..60_u32).map(|index| {
        let (col, row) = (index % 10, index / 10);
        let [r, g, b] = PALETTE.iter().cycle().nth(index as usize).copied().unwrap_or_default();
        command(
            Part::Border,
            None,
            Op::Stroke {
                rect: Rect::new(
                    col as f32 * 64.0 + 3.3 + jitter(col + row, 0.1) * 2.0,
                    row as f32 * 64.0 + 2.7 + jitter(row * 3 + col, 0.5) * 2.0,
                    52.4,
                    41.6,
                ),
                radii: Radii::all(9.0),
                width: 1.0,
                color: Color::rgb(r, g, b),
            },
        )
    }))
}

fn render(list: &DisplayList, size: (u32, u32), simd: SimdLevel) -> Frame {
    let mut renderer = CpuRenderer::new(SharedText::new());
    renderer.set_simd(simd);
    renderer
        .render(list, size.0, size.1, Color::rgb(255, 255, 255), &NoAssets)
        .expect("valid size")
        .frame
}

fn differing(a: &Frame, b: &Frame) -> (usize, u8) {
    let pairs = a.data().iter().zip(b.data());
    let count = a
        .data()
        .chunks(4)
        .zip(b.data().chunks(4))
        .filter(|(a, b)| a != b)
        .count();
    (count, pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0))
}

#[test]
fn levels_without_fused_multiply_add_draw_the_same_bytes_and_fused_ones_differ_by_a_level() {
    for (list, size) in [(scene(), SIZE), (rings(), (640, 400))] {
        let reference = render(&list, size, SimdLevel::Reference);
        assert_eq!(render(&list, size, SimdLevel::Reference), reference, "repeatable");
        for level in SimdLevel::supported().into_iter().chain([SimdLevel::Fastest]) {
            let (count, most) = differing(&render(&list, size, level), &reference);
            if level.is_fused() {
                assert!(most <= 1, "{level:?}: {count} pixels differ by up to {most}");
            } else {
                assert_eq!((count, most), (0, 0), "{level:?}");
            }
        }
    }
}
