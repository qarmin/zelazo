use zelazo_ir::NodeKey;

use super::*;

fn fill(rect: Rect, clip: Option<Rect>) -> Command {
    Command::new(
        NodeKey::new("a"),
        Part::Fill,
        clip,
        Op::Fill {
            rect,
            radii: crate::Radii::ZERO,
            color: Color::rgb(1, 2, 3),
        },
    )
}

#[test]
fn hash_covers_geometry_clip_and_paint() {
    let base = fill(Rect::new(0.0, 0.0, 10.0, 10.0), None);
    assert_eq!(base.hash, fill(Rect::new(0.0, 0.0, 10.0, 10.0), None).hash);
    assert_ne!(base.hash, fill(Rect::new(0.0, 0.0, 11.0, 10.0), None).hash);
    assert_ne!(
        base.hash,
        fill(Rect::new(0.0, 0.0, 10.0, 10.0), Some(Rect::new(0.0, 0.0, 5.0, 5.0))).hash
    );
    let other_color = Command::new(
        NodeKey::new("a"),
        Part::Fill,
        None,
        Op::Fill {
            rect: base.op.rect(),
            radii: crate::Radii::ZERO,
            color: Color::rgb(9, 9, 9),
        },
    );
    assert_ne!(base.hash, other_color.hash);
}

#[test]
fn bounds_are_cut_by_the_clip_and_empty_when_fully_clipped() {
    let clipped = fill(
        Rect::new(0.0, 0.0, 100.0, 100.0),
        Some(Rect::new(10.0, 10.0, 20.0, 20.0)),
    );
    assert_eq!(clipped.bounds(), Some(Rect::new(10.0, 10.0, 20.0, 20.0)));
    let hidden = fill(Rect::new(0.0, 0.0, 10.0, 10.0), Some(Rect::default()));
    assert_eq!(hidden.bounds(), None);
}

#[test]
fn shadow_and_stroke_extend_beyond_their_rect() {
    let shadow = Op::Shadow {
        rect: Rect::new(10.0, 10.0, 20.0, 20.0),
        radii: crate::Radii::all(4.0),
        shadow: Shadow {
            x: 0.0,
            y: 2.0,
            blur: 8.0,
            spread: 0.0,
            color: Color::rgba(0, 0, 0, 100),
        },
    };
    assert_eq!(shadow.extent(), Rect::new(-4.0, -2.0, 48.0, 48.0));
    let stroke = Op::Stroke {
        rect: Rect::new(10.0, 10.0, 20.0, 20.0),
        radii: crate::Radii::ZERO,
        width: 2.0,
        color: Color::rgb(0, 0, 0),
    };
    assert_eq!(stroke.extent(), Rect::new(9.0, 9.0, 22.0, 22.0));
}

#[test]
fn commands_round_trip_through_json() {
    let command = fill(Rect::new(1.0, 2.0, 3.0, 4.0), Some(Rect::new(0.0, 0.0, 9.0, 9.0)));
    let json = serde_json::to_string(&command).unwrap();
    assert_eq!(serde_json::from_str::<Command>(&json).unwrap(), command);
}
