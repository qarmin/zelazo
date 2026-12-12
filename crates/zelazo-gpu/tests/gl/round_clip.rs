use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Radii};
use zelazo_theme::Color;

use crate::fixture::benches;

/// A menu with round corners clipping its rows: a row filling it, a row that reaches past it, and a box whose clip is
/// another box inside the menu with only its top left corner on the menu's.
fn menu() -> DisplayList {
    let clip = Rect::new(20.5, 10.25, 140.0, 90.0);
    let row = |key: &str, rect: Rect, color: Color, clip: Rect, radii: Radii| {
        Command::new(
            zelazo_ir::NodeKey::new(key),
            zelazo_scene::Part::Fill,
            Some(clip),
            Op::Fill {
                rect,
                radii: Radii::ZERO,
                color,
            },
        )
        .rounded_clip(radii)
    };
    DisplayList::from_iter([
        row(
            "back",
            Rect::new(0.0, 0.0, 240.0, 160.0),
            Color::rgb(30, 30, 40),
            Rect::new(0.0, 0.0, 240.0, 160.0),
            Radii::ZERO,
        ),
        row(
            "top",
            Rect::new(0.0, 0.0, 240.0, 40.0),
            Color::rgb(220, 60, 40),
            clip,
            Radii::all(16.0),
        ),
        row(
            "bottom",
            Rect::new(10.0, 60.0, 200.0, 60.0),
            Color::rgb(40, 160, 220),
            clip,
            Radii::new([16.0, 16.0, 6.0, 30.0]),
        ),
        row(
            "inner",
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Color::rgb(240, 220, 60),
            Rect::new(20.5, 10.25, 50.0, 50.0),
            Radii::new([16.0, 0.0, 0.0, 0.0]),
        ),
    ])
}

#[test]
fn a_clip_with_round_corners_cuts_as_the_reference_does() {
    let scene = menu();
    for mut bench in benches() {
        let (result, _) = bench.against(&scene, &NoAssets, 3);
        assert!(
            result.percent() < 0.5 && result.max_delta <= 64,
            "{:?}: {result:?}",
            bench.level()
        );
    }
}
