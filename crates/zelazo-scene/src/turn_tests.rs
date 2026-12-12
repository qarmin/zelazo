use std::sync::Arc;

use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_theme::Color;

use super::*;
use crate::op::{Command, Op, Part};

fn fill(key: &str, rect: Rect, turn: Option<&Arc<Turn>>) -> Arc<Command> {
    let op = Op::Fill {
        rect,
        radii: crate::Radii::ZERO,
        color: Color::rgb(1, 2, 3),
    };
    let mut command = Command::new(NodeKey::new(key), Part::Fill, None, op);
    command.turn = turn.cloned();
    Arc::new(command)
}

fn turn(key: &str, angle: f32, above: Option<&Arc<Turn>>) -> Arc<Turn> {
    Arc::new(Turn {
        key: NodeKey::new(key),
        angle,
        center: [10.0, 10.0],
        clip: None,
        outer: None,
        above: above.cloned(),
        moved: None,
    })
}

#[test]
fn a_quarter_turn_takes_a_wide_box_to_a_tall_one_on_whole_pixels() {
    let box_ = fill("a", Rect::new(0.0, 5.0, 20.0, 10.0), None);
    let rect = turned_rect(&[box_], 90.0, [10.0, 10.0]);
    assert_eq!(rect, Rect::new(4.0, -1.0, 12.0, 22.0));
    let [x, y] = turned_point([20.0, 10.0], 90.0, [10.0, 10.0]);
    assert!(
        (x - 10.0).abs() < 1e-4 && (y - 20.0).abs() < 1e-4,
        "clockwise on a screen: right goes down"
    );
}

#[test]
fn runs_under_one_turned_node_become_one_command_nested_as_the_nodes_are() {
    let outer = turn("outer", 30.0, None);
    let inner = turn("inner", 45.0, Some(&outer));
    let at = Rect::new(0.0, 0.0, 20.0, 20.0);
    let list = [
        fill("before", at, None),
        fill("outer", at, Some(&outer)),
        fill("inner", at, Some(&inner)),
        fill("in-inner", at, Some(&inner)),
        fill("after-inner", at, Some(&outer)),
        fill("after", at, None),
    ];
    let grouped = group_turned(list.to_vec(), true);
    let keys = |commands: &[Arc<Command>]| -> Vec<(String, Part)> {
        commands
            .iter()
            .map(|command| (command.key.to_string(), command.part))
            .collect()
    };
    assert_eq!(
        keys(&grouped),
        [
            ("before".to_owned(), Part::Fill),
            ("outer".to_owned(), Part::Turned),
            ("after".to_owned(), Part::Fill)
        ]
    );
    let Op::Turned { commands, angle, .. } = &grouped[1].op else {
        panic!("a turned layer")
    };
    assert_eq!(*angle, 30.0);
    assert_eq!(
        keys(commands),
        [
            ("outer".to_owned(), Part::Fill),
            ("inner".to_owned(), Part::Turned),
            ("after-inner".to_owned(), Part::Fill)
        ]
    );
    let Op::Turned { commands, angle, .. } = &commands[1].op else {
        panic!("a nested turned layer")
    };
    assert_eq!(*angle, 45.0);
    assert_eq!(keys(commands).len(), 2);
}

#[test]
fn a_turned_layer_hashes_what_is_in_it() {
    let turned = turn("t", 10.0, None);
    let at = Rect::new(0.0, 0.0, 20.0, 20.0);
    let one = group_turned(vec![fill("a", at, Some(&turned))], true);
    let other = group_turned(vec![fill("a", Rect::new(1.0, 0.0, 20.0, 20.0), Some(&turned))], true);
    assert_ne!(one[0].hash, other[0].hash);
    assert_eq!(
        one[0].hash,
        group_turned(vec![fill("a", at, Some(&turned))], true)[0].hash
    );
}
