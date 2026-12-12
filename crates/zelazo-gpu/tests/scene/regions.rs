//! Repainting only the damaged regions gives the frame a whole draw gives: with a translucent background, and with
//! more regions than a frame paints one by one, merged first.

use zelazo_gpu::{PixelRect, merged_regions, read_pixels, wgpu};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Frame, compare};
use zelazo_scene::{Damage, DisplayList, Op, diff};
use zelazo_theme::Color;

use crate::fixture::{Bench, SIZE, bench, list};

fn boxes(shift: f32) -> DisplayList {
    let mut ops = Vec::new();
    for index in 0..30_u8 {
        let (column, row) = (f32::from(index % 6), f32::from(index / 6));
        let moved = if index % 2 == 0 { shift } else { 0.0 };
        let tone = shift as u8 * 20;
        ops.push((
            None,
            Op::Fill {
                rect: Rect::new(4.0 + column * 38.0 + moved, 4.0 + row * 30.0, 14.0, 14.0),
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgba(40 + index * 7, 120 + tone, 200 - index * 5, 180),
            },
        ));
    }
    list(ops)
}

fn draw(bench: &mut Bench, scene: &DisplayList, background: Color, regions: Option<&[PixelRect]>) -> Frame {
    bench.renderer.prepare(
        &bench.gpu.device,
        &bench.gpu.queue,
        scene,
        &bench.assets,
        SIZE,
        background,
    );
    let mut encoder = bench
        .gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    match regions {
        Some(regions) => bench.renderer.draw_regions(&mut encoder, &bench.target.view, regions),
        None => bench.renderer.draw(&mut encoder, &bench.target.view),
    }
    bench.gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&bench.gpu.device, &bench.gpu.queue, &bench.target).expect("pixels read back");
    Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame")
}

#[test]
fn many_regions_merged_and_a_translucent_background_repaint_what_a_whole_draw_paints() {
    let Some(mut bench) = bench() else { return };
    let (before, after) = (boxes(0.0), boxes(3.0));
    let Damage::Regions(regions) = diff(&before, &after).damage else {
        panic!("regions")
    };
    let regions: Vec<PixelRect> = regions
        .iter()
        .filter_map(|r| PixelRect::covering(r.x, r.y, r.width, r.height, SIZE))
        .map(|region| region.grown(SIZE))
        .collect();
    assert!(regions.len() > 16, "{} regions", regions.len());
    let merged = merged_regions(regions, 16);
    assert_eq!(merged.len(), 16);
    for background in [Color::rgb(24, 26, 32), Color::rgba(24, 26, 32, 128)] {
        let whole = draw(&mut bench, &after, background, None);
        draw(&mut bench, &before, background, None);
        let repainted = draw(&mut bench, &after, background, Some(&merged));
        let result = compare(&whole, &repainted, 0).expect("equal sizes");
        assert!(result.is_identical(), "{background:?}: {result:?}");
    }
}
