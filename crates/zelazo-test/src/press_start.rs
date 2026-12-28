//! What a drag remembers of its press: where it was and the number the node showed then, so that Shift can slow the drag
//! down and the number can be given back.

use zelazo_app::{AnyMsg, DragMove, EventData};
use zelazo_ir::{EventKind, NodeKey, Value};
use zelazo_layout::Point;

use crate::{HarnessError, harness::HarnessCore};

/// The part of the pointer's way with Shift held that counts for `DragMove::way`.
const SLOWED_TO: f32 = 0.1;

pub(crate) struct PressStart {
    key: NodeKey,
    pub at: Point,
    pub on_grip: bool,
    /// What the node showed as `State::value`.
    number: Option<f64>,
    /// How far the slowed pointer is behind the real one.
    behind: (f32, f32),
}

impl HarnessCore {
    /// To be asked before the press changes anything, while the last frame still says where the grip is.
    pub(crate) fn start_of_press(&mut self, key: &NodeKey, at: Point) -> PressStart {
        let number = match self.runtime.node().find(key).map(|node| &node.state.value) {
            Some(Some(Value::Number(number))) => Some(*number),
            _ => None,
        };
        PressStart {
            on_grip: self.on_grip(key, at),
            key: key.clone(),
            at,
            number,
            behind: (0.0, 0.0),
        }
    }

    /// Whether the held button drags a number that can be given back. A node that hears `DragCancel` does it by itself.
    pub(crate) fn drags_number(&self) -> bool {
        self.dragged
            && self.press_start.as_ref().is_some_and(|start| {
                start.number.is_some()
                    && self.tracker.pressed() == Some(&start.key)
                    && self.handles(&start.key, EventKind::SetValue)
                    && !self.handles(&start.key, EventKind::DragCancel)
            })
    }

    pub(crate) fn give_number_back(&mut self) -> Option<AnyMsg> {
        let start = self.press_start.take()?;
        let number = EventData::SetValue(start.number?);
        self.tell_if_heard(&start.key, &number).ok().flatten()
    }

    /// The pointer went on by `dx` and `dy` with the button held.
    pub(crate) fn note_drag_step(&mut self, dx: f32, dy: f32) {
        if let Some(start) = &mut self.press_start
            && self.held_modifiers.shift
        {
            start.behind.0 += dx * (1.0 - SLOWED_TO);
            start.behind.1 += dy * (1.0 - SLOWED_TO);
        }
    }

    /// `drag` of `key`, with the pointer at `point`, and what its press says.
    pub(crate) fn since_press(
        &mut self,
        key: &NodeKey,
        point: Point,
        drag: DragMove,
    ) -> Result<DragMove, HarnessError> {
        let Some(start) = &self.press_start else {
            return Ok(drag);
        };
        let (at, on_grip, number, behind) = (start.at, start.on_grip, start.number, start.behind);
        let slowed = if behind == (0.0, 0.0) {
            (drag.x, drag.y)
        } else {
            let point = Point {
                x: point.x - behind.0,
                y: point.y - behind.1,
            };
            let (x, y, _) = self.local_and_size(key, point)?;
            (x, y)
        };
        let (from_x, from_y, _) = self.local_and_size(key, at)?;
        Ok(DragMove {
            on_grip,
            slowed,
            way: (slowed.0 - from_x, slowed.1 - from_y),
            began: number,
            ..drag
        })
    }
}
