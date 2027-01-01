//! A repaint of a region must give the bytes of a full render, wherever the region starts: `vello_cpu`'s pixels depend on
//! where its tiles lie and on every clip edge, so a region is rasterized from the context of the whole surface
//! (`EXTERNAL_DEPS.md` `vello_cpu`).

use zelazo_ir::LineCap;
use zelazo_layout::Rect;
use zelazo_raster_cpu::CpuRenderer;
use zelazo_scene::{DisplayList, NoAssets, Op, Part};
use zelazo_text::SharedText;
use zelazo_theme::Color;

use crate::{BACKGROUND, command, fill_op};

fn scene() -> DisplayList {
    let dot = |x: f32, y: f32, color: Color| {
        command(
            Part::Content,
            None,
            Op::Polyline {
                rect: Rect::new(x - 5.0, y - 5.0, 10.0, 10.0),
                points: vec![[x, y]],
                width: 8.0,
                closed: false,
                breaks: vec![],
                cap: LineCap::Round,
                dash: None,
                color,
                turning: None,
            },
        )
    };
    let mut points: Vec<[f32; 2]> = (0..240)
        .map(|i| [82.84167 + i as f32 * 2.84167, 332.0 - 70.0 * ((i as f32) * 0.07).sin()])
        .collect();
    points.extend([[762.0, 428.0], [82.84167, 428.0]]);
    DisplayList::from_iter([
        command(
            Part::Fill,
            None,
            fill_op(Rect::new(16.0, 172.0, 901.0, 292.0), 6.0, Color::rgb(28, 31, 38)),
        ),
        command(
            Part::Fill,
            None,
            Op::Polygon {
                rect: Rect::new(80.0, 200.0, 700.0, 230.0),
                points,
                color: Color::rgba(79, 140, 255, 56),
            },
        ),
        dot(557.4, 365.2754, Color::rgb(79, 140, 255)),
        dot(557.4, 278.65594, Color::rgb(245, 165, 36)),
        command(
            Part::Content,
            Some(Rect::new(300.3, 250.2, 200.4, 120.6)),
            fill_op(
                Rect::new(280.0, 240.0, 260.0, 150.0),
                9.0,
                Color::rgba(240, 120, 60, 150),
            ),
        ),
    ])
}

#[test]
fn a_region_starting_anywhere_repaints_the_bytes_of_a_full_render() {
    let list = scene();
    let mut renderer = CpuRenderer::new(SharedText::new());
    let full = renderer.render(&list, 940, 480, BACKGROUND, &NoAssets).unwrap().frame;
    for (x, y) in [
        (552.4, 210.0),
        (551.0, 213.0),
        (553.0, 277.0),
        (300.0, 250.0),
        (301.5, 251.5),
        (0.0, 0.0),
        (500.0, 100.0),
    ] {
        let mut part = full.clone();
        renderer.repaint(&mut part, &list, &[Rect::new(x, y, 37.0, 219.0)], BACKGROUND, &NoAssets);
        assert_eq!(part, full, "region at {x},{y}");
    }
}
