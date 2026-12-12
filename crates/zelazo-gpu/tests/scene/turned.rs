use std::sync::Arc;

use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, Op, Part, Radii, Turn, turned_command};
use zelazo_theme::Color;

use crate::fixture::bench;

/// A card with a title turned by 30 degrees over a fill: the layer is drawn on the CPU and shown as a picture.
fn turned_card() -> DisplayList {
    let fill = |key: &str, rect: Rect, radius: f32, color: Color| {
        Arc::new(Command::new(
            zelazo_ir::NodeKey::new(key),
            Part::Fill,
            None,
            Op::Fill {
                rect,
                radii: Radii::all(radius),
                color,
            },
        ))
    };
    let turn = Turn {
        key: zelazo_ir::NodeKey::new("card"),
        angle: 30.0,
        center: [120.0, 80.0],
        clip: Some(Rect::new(0.0, 0.0, 240.0, 150.0)),
        outer: None,
        above: None,
        moved: None,
    };
    let card = turned_command(
        &turn,
        vec![
            fill("card", Rect::new(60.0, 60.0, 120.0, 40.0), 6.0, Color::rgb(220, 60, 40)),
            fill(
                "button",
                Rect::new(70.0, 68.0, 40.0, 24.0),
                6.0,
                Color::rgba(40, 90, 220, 200),
            ),
        ],
    );
    DisplayList {
        commands: vec![
            fill(
                "ground",
                Rect::new(0.0, 0.0, 240.0, 160.0),
                0.0,
                Color::rgb(235, 238, 245),
            ),
            Arc::new(card),
        ],
    }
}

#[test]
fn a_turned_layer_is_the_reference_picture() {
    let Some(mut bench) = bench() else { return };
    let scene = turned_card();
    let (result, _) = bench.against_reference(&scene, 1);
    assert!(result.percent() < 0.1, "{result:?}");
    let (drawn, _) = bench.draw(&scene);
    assert_eq!(drawn.pixel(120, 80), Some([220, 60, 40, 255]), "the middle of the card");
    assert_eq!(
        drawn.pixel(61, 99),
        Some([235, 238, 245, 255]),
        "its upright corner is empty"
    );
}
