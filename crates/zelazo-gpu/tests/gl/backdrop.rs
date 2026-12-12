use zelazo_layout::Rect;
use zelazo_raster_cpu::compare;
use zelazo_scene::{DisplayList, NoAssets, Op};
use zelazo_theme::Color;

use crate::fixture::{at, benches, fill};

/// Bars under a frosted panel with round corners, and a second backdrop with square bottom corners under a clip
/// over the first faded to two thirds, as in the wgpu test.
fn frosted() -> DisplayList {
    let mut commands: Vec<_> = (0..30)
        .map(|bar| {
            let color = if bar % 2 == 0 {
                Color::rgb(240, 200, 40)
            } else {
                Color::rgb(20, 40, 160)
            };
            fill(
                &format!("bar{bar}"),
                Rect::new(bar as f32 * 8.0, 0.0, 4.0, 160.0),
                0.0,
                color,
            )
        })
        .collect();
    let square_bottom = [true, true, false, false];
    let backdrop = |rect, radius, corners, (blur, tint)| Op::Backdrop {
        rect,
        radii: zelazo_scene::Radii::only(radius, corners),
        blur,
        tint,
    };
    commands.extend([
        at(
            "panel",
            None,
            backdrop(
                Rect::new(20.5, 10.25, 120.0, 70.0),
                12.0,
                [true; 4],
                (4.0, Color::white()),
            ),
        ),
        fill(
            "tint",
            Rect::new(20.5, 10.25, 120.0, 70.0),
            0.0,
            Color::rgba(255, 255, 255, 60),
        ),
        at(
            "over",
            Some(Rect::new(0.0, 0.0, 200.0, 150.0)),
            backdrop(
                Rect::new(100.0, 60.0, 120.0, 80.0),
                8.0,
                square_bottom,
                (2.5, Color::rgba(255, 255, 255, 170)),
            ),
        ),
    ]);
    DisplayList::from_iter(commands)
}

#[test]
fn a_backdrop_blurs_what_lies_under_it_as_the_reference_does() {
    let scene = frosted();
    for mut bench in benches() {
        let (result, _) = bench.against(&scene, &NoAssets, 3);
        assert!(
            result.percent() < 0.5 && result.max_delta <= 48,
            "{:?}: {result:?}",
            bench.level()
        );
        let (once, _) = bench.draw(&scene, &NoAssets);
        let (again, _) = bench.draw(&scene, &NoAssets);
        let same = compare(&once, &again, 0).expect("equal sizes");
        assert!(
            same.is_identical(),
            "{:?}: the kept textures draw the same: {same:?}",
            bench.level()
        );
    }
}
