//! Repainting only the damaged regions gives the frame a whole draw gives, at every level of OpenGL: with a
//! translucent background, and with more regions than a frame paints one by one, merged first.

use zelazo_gpu::{PixelRect, merged_regions};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Frame, compare};
use zelazo_scene::{Damage, DisplayList, NoAssets, diff};
use zelazo_theme::Color;

use crate::fixture::{BACKGROUND, Bench, SIZE, benches, fill};

fn boxes(shift: f32) -> DisplayList {
    let tone = shift as u8 * 20;
    DisplayList::from_iter((0..30_u8).map(|index| {
        let (column, row) = (f32::from(index % 6), f32::from(index / 6));
        let moved = if index % 2 == 0 { shift } else { 0.0 };
        let rect = Rect::new(4.0 + column * 38.0 + moved, 4.0 + row * 30.0, 14.0, 14.0);
        fill(
            &format!("box{index}"),
            rect,
            0.0,
            Color::rgba(40 + index * 7, 120 + tone, 200 - index * 5, 180),
        )
    }))
}

fn draw(bench: &mut Bench, scene: &DisplayList, background: Color, regions: Option<&[PixelRect]>) -> Frame {
    let canvas = bench.canvas();
    let gl = bench.context.gl();
    bench.renderer.prepare(gl, scene, &NoAssets, SIZE, background);
    match regions {
        Some(regions) => bench.renderer.draw_regions(gl, &canvas, regions),
        None => bench.renderer.draw(gl, &canvas),
    }
    bench.read()
}

#[test]
fn many_regions_merged_and_a_translucent_background_repaint_what_a_whole_draw_paints() {
    for mut bench in benches() {
        let (before, after) = (boxes(0.0), boxes(3.0));
        let Damage::Regions(regions) = diff(&before, &after).damage else {
            panic!("regions")
        };
        let regions: Vec<PixelRect> = regions
            .iter()
            .filter_map(|r| PixelRect::covering(r.x, r.y, r.width, r.height, SIZE))
            .map(|region| region.grown(SIZE))
            .collect();
        let merged = merged_regions(regions, 16);
        assert_eq!(merged.len(), 16);
        for background in [Color::rgb(24, 26, 32), Color::rgba(24, 26, 32, 128)] {
            let whole = draw(&mut bench, &after, background, None);
            draw(&mut bench, &before, background, None);
            let repainted = draw(&mut bench, &after, background, Some(&merged));
            let result = compare(&whole, &repainted, 0).expect("equal sizes");
            assert!(result.is_identical(), "{:?} {background:?}: {result:?}", bench.level());
        }
    }
}

/// A rounded box of a class of its own below a pixel each, more than twice the quads a 16 bit index reaches on
/// OpenGL ES 2.0 (four vertices a quad).
fn pixels(seed: u8) -> DisplayList {
    let (width, height) = (SIZE.0 as u16, 150_u16);
    let rounded = fill(
        "rounded",
        Rect::new(20.0, 152.0, 60.0, 6.0),
        3.0,
        Color::rgb(seed, 200, 90),
    );
    DisplayList::from_iter(std::iter::once(rounded).chain((0..width * height).map(|index| {
        let (x, y) = (index % width, index / width);
        let color = Color::rgb(x as u8, y as u8, (index as u8).wrapping_add(seed));
        fill(
            &format!("pixel{index}"),
            Rect::new(f32::from(x), f32::from(y), 1.0, 1.0),
            0.0,
            color,
        )
    })))
}

#[test]
fn more_quads_than_an_index_reaches_are_drawn_whole_and_by_regions() {
    for mut bench in benches() {
        let (result, stats) = bench.against(&pixels(0), &NoAssets, 6);
        assert!(result.percent() < 0.1, "{:?}: {result:?}", bench.level());
        assert_eq!(stats.instances, 36_001);
        let whole = draw(&mut bench, &pixels(7), BACKGROUND, None);
        draw(&mut bench, &pixels(0), BACKGROUND, None);
        let everything = [PixelRect {
            x: 0,
            y: 0,
            width: SIZE.0,
            height: SIZE.1,
        }];
        let repainted = draw(&mut bench, &pixels(7), BACKGROUND, Some(&everything));
        let result = compare(&whole, &repainted, 0).expect("equal sizes");
        assert!(result.is_identical(), "{:?}: {result:?}", bench.level());
    }
}
