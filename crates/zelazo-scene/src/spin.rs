//! Lines that turn on the clock (`Polyline::spin`): the animator puts each at its angle of the moment, so a spinner
//! costs a frame of the renderer only, with no view, layout or scene built for it.

use std::sync::Arc;

use crate::{
    list::DisplayList,
    op::{Command, Op, Turning, polyline_bounds},
};

pub(crate) fn turns(command: &Command) -> bool {
    matches!(command.op, Op::Polyline { turning: Some(_), .. })
}

/// Turns every turning line of `list` to where it is at `now_ms`; returns when the next of them moves on.
pub(crate) fn turn_lines(list: &mut DisplayList, now_ms: u64) -> Option<u64> {
    let mut due: Option<u64> = None;
    for command in &mut list.commands {
        let Op::Polyline {
            turning: Some(Turning { center, width, spin }),
            ..
        } = command.op
        else {
            continue;
        };
        let (angle, next) = spin.at(now_ms);
        due = Some(due.map_or(next, |due| due.min(next)));
        let moved = if spin.slide {
            slid(command, center[0] - width / 2.0, width, angle / 360.0)
        } else if angle != 0.0 {
            turned(command, center, angle)
        } else {
            continue;
        };
        *command = Arc::new(moved);
    }
    due
}

/// Moves the line by `fraction` of its pass: at 0 it is just outside the left edge of the box at `left`, at 1 just
/// outside the right one.
fn slid(command: &Command, left: f32, width: f32, fraction: f32) -> Command {
    let mut op = command.op.clone();
    if let Op::Polyline {
        rect,
        points,
        width: stroke,
        ..
    } = &mut op
    {
        let shift = (left - (rect.x + rect.width)) + fraction * (width + rect.width);
        for point in points.iter_mut() {
            point[0] += shift;
        }
        *rect = polyline_bounds(points, *stroke);
    }
    rebuilt(command, op)
}

fn turned(command: &Command, [cx, cy]: [f32; 2], degrees: f32) -> Command {
    let mut op = command.op.clone();
    if let Op::Polyline {
        rect, points, width, ..
    } = &mut op
    {
        let (sin, cos) = degrees.to_radians().sin_cos();
        for [x, y] in points.iter_mut() {
            let (dx, dy) = (*x - cx, *y - cy);
            (*x, *y) = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
        }
        *rect = polyline_bounds(points, *width);
    }
    rebuilt(command, op)
}

fn rebuilt(command: &Command, op: Op) -> Command {
    let mut rebuilt =
        Command::new(command.key.clone(), command.part, command.clip, op).rounded_clip(command.clip_radii);
    rebuilt.moved.clone_from(&command.moved);
    rebuilt
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{LineCap, NodeKey, Spin};
    use zelazo_theme::Color;

    use super::*;
    use crate::op::Part;

    fn spin(turn_ms: u32, steps: u16) -> Spin {
        Spin::new(turn_ms, steps)
    }

    fn line(turning: Option<Turning>) -> DisplayList {
        let points = vec![[50.0, 10.0], [60.0, 10.0]];
        let op = Op::Polyline {
            rect: polyline_bounds(&points, 2.0),
            points,
            width: 2.0,
            closed: false,
            breaks: Vec::new(),
            cap: LineCap::Round,
            dash: None,
            color: Color::rgb(0, 0, 0),
            turning,
        };
        DisplayList {
            commands: vec![Arc::new(Command::new(NodeKey::new("line"), Part::Content, None, op))],
        }
    }

    fn points(list: &DisplayList) -> Vec<[f32; 2]> {
        match &list.commands[0].op {
            Op::Polyline { points, .. } => points.iter().map(|[x, y]| [x.round(), y.round()]).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_spin_jumps_by_steps_and_asks_for_a_frame_at_the_next_one() {
        let thirty = spin(1000, 30);
        assert_eq!(thirty.at(0), (0.0, 34));
        assert_eq!(thirty.at(33), (0.0, 34));
        assert_eq!(thirty.at(34), (12.0, 67));
        assert_eq!(thirty.at(2_999), (348.0, 3_000));
        let (angle, next) = spin(7, 3).at(1_000);
        assert_eq!((angle, next), (240.0, 1_001));
    }

    #[test]
    fn a_turning_line_is_turned_clockwise_about_its_center_and_another_is_left_as_it_is() {
        let center = Turning {
            center: [50.0, 50.0],
            width: 100.0,
            spin: spin(1000, 4),
        };
        let mut still = line(None);
        let kept = Arc::clone(&still.commands[0]);
        assert_eq!(turn_lines(&mut still, 250), None);
        assert!(Arc::ptr_eq(&kept, &still.commands[0]));

        let mut start = line(Some(center));
        let kept = Arc::clone(&start.commands[0]);
        assert_eq!(turn_lines(&mut start, 10), Some(250));
        assert!(
            Arc::ptr_eq(&kept, &start.commands[0]),
            "at the start of a turn it stays"
        );

        let mut quarter = line(Some(center));
        assert_eq!(turn_lines(&mut quarter, 260), Some(500));
        // From above the center to its right: clockwise on the screen.
        assert_eq!(points(&quarter), vec![[90.0, 50.0], [90.0, 60.0]]);
        let rect = quarter.commands[0].op.rect();
        assert!(rect.x > 85.0 && rect.y > 45.0, "{rect:?}");
        assert_ne!(quarter.commands[0].hash, kept.hash);
    }

    #[test]
    fn a_sliding_line_passes_the_box_from_outside_its_left_edge_to_outside_its_right_one() {
        let sliding = Turning {
            center: [50.0, 50.0],
            width: 100.0,
            spin: Spin::sliding(1000, 4),
        };
        let mut start = line(Some(sliding));
        assert_eq!(turn_lines(&mut start, 10), Some(250));
        let first = start.commands[0].op.rect();
        assert_eq!(
            (first.x + first.width).round(),
            0.0,
            "at the start it is just outside the left edge"
        );

        let mut half = line(Some(sliding));
        assert_eq!(turn_lines(&mut half, 510), Some(750));
        let rect = half.commands[0].op.rect();
        assert_eq!(
            (rect.x + rect.width / 2.0).round(),
            50.0,
            "halfway it is in the middle of the box"
        );
        assert_eq!(points(&half), vec![[45.0, 10.0], [55.0, 10.0]]);
    }
}
