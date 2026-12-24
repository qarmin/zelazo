//! A press of the secondary or the middle button that lasts, on a node that asked for it (`Element::pressed_by`).

use zelazo_app::{AnyMsg, DragMove, EventData, Modifiers, PointerButton};
use zelazo_ir::{EventKind, NodeKey};
use zelazo_layout::Point;

use crate::{HarnessError, harness::HarnessCore, input::ancestors_and_self, side_buttons::click_of_button};

/// How far the pointer goes before a press that may still be a click is a drag: a hand that shakes still clicks.
const SLOP: f32 = 4.0;

#[derive(Clone)]
pub(crate) struct HeldButton {
    key: NodeKey,
    button: PointerButton,
    from: Point,
    last: Point,
    modifiers: Modifiers,
    dragged: bool,
    /// The ancestors of the node, nearest first: one of them takes the press over when the node leaves the tree.
    around: Vec<NodeKey>,
}

impl HarnessCore {
    /// The button other than the main one that a node holds now.
    pub fn held_button(&self) -> Option<PointerButton> {
        self.held_button.as_ref().map(|held| held.button)
    }

    pub(crate) fn held_by(&self) -> Option<&NodeKey> {
        self.held_button.as_ref().map(|held| &held.key)
    }

    pub(crate) fn takes_button(&self, key: &NodeKey, button: PointerButton) -> bool {
        let switch = match button {
            PointerButton::Secondary => EventKind::PressedBySecondary,
            PointerButton::Middle => EventKind::PressedByMiddle,
            PointerButton::Primary | PointerButton::Back | PointerButton::Forward => return false,
        };
        let node = self.runtime.node().find(key);
        node.is_some_and(|node| node.listens.contains(switch) && !node.state.disabled)
    }

    pub(crate) fn hold_button(
        &mut self,
        key: &NodeKey,
        point: Point,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        if self.held_button.is_some() || self.tracker.pressed().is_some() {
            return Ok(None);
        }
        let mut around = ancestors_and_self(self.runtime.node(), key);
        around.retain(|ancestor| ancestor != key);
        self.held_button = Some(HeldButton {
            key: key.clone(),
            button,
            from: point,
            last: point,
            modifiers,
            dragged: false,
            around,
        });
        self.held_modifiers = modifiers;
        self.press_start = Some(self.start_of_press(key, point));
        self.pointer = Some(point);
        if !self.handles(key, EventKind::PointerDown) {
            return Ok(None);
        }
        self.send_side_press(key, point, button, modifiers, EventData::PointerDown)
    }

    /// The pointer moved with the button held.
    pub(crate) fn drag_held(&mut self, point: Point) -> Result<Option<AnyMsg>, HarnessError> {
        self.pointer = Some(point);
        self.keep_held_alive();
        let Some(held) = &mut self.held_button else {
            return Ok(None);
        };
        let started = !held.dragged;
        let gone = (point.x - held.from.x).hypot(point.y - held.from.y);
        let (key, button, last) = (held.key.clone(), held.button, held.last);
        if started && gone < SLOP && self.handles(&key, click_of_button(button).0) {
            return Ok(None);
        }
        if let Some(held) = &mut self.held_button {
            held.last = point;
            held.dragged = true;
        }
        if !self.handles(&key, EventKind::Drag) {
            return Ok(None);
        }
        let (dx, dy) = (point.x - last.x, point.y - last.y);
        self.note_drag_step(dx, dy);
        let drag = DragMove {
            dx,
            dy,
            started,
            ..self.drag_of_held(&key, point)?
        };
        self.tell(&key, &EventData::Drag(drag))
    }

    /// The button went up at `point`, or where the pointer is.
    pub(crate) fn let_go(&mut self, point: Option<Point>) -> Result<Option<AnyMsg>, HarnessError> {
        self.keep_held_alive();
        let Some(held) = self.held_button.clone() else {
            return Ok(None);
        };
        let point = point.unwrap_or(held.last);
        self.pointer = Some(point);
        let drop = held.dragged.then(|| self.drag_of_held(&held.key, point)).transpose()?;
        self.held_button = None;
        let up = self.tell_if_heard(&held.key, &EventData::PointerUp)?;
        let (kind, wrap) = click_of_button(held.button);
        let last = match drop {
            Some(drop) => self.tell_if_heard(&held.key, &EventData::Drop(drop))?,
            None if self.handles(&held.key, kind) => {
                self.send_side_press(&held.key, point, held.button, held.modifiers, wrap)?
            }
            None => None,
        };
        self.hover((point.x, point.y))?;
        Ok(last.or(up))
    }

    /// The press is lost: the pointer left the window or the system took it away.
    pub(crate) fn lose_held_button(&mut self) -> Option<AnyMsg> {
        self.keep_held_alive();
        let held = self.held_button.take()?;
        drop(self.tell_if_heard(&held.key, &EventData::PointerUp));
        if !held.dragged {
            return None;
        }
        self.tell_if_heard(&held.key, &EventData::DragCancel).ok().flatten()
    }

    /// The node the button drags now.
    pub(crate) fn dragged_by_button(&self) -> Option<&NodeKey> {
        self.held_button
            .as_ref()
            .filter(|held| held.dragged)
            .map(|held| &held.key)
    }

    pub(crate) fn tell_if_heard(&mut self, key: &NodeKey, data: &EventData) -> Result<Option<AnyMsg>, HarnessError> {
        // What an earlier message did may have taken the node away.
        if !self.handles(key, data.kind()) {
            return Ok(None);
        }
        self.tell(key, data)
    }

    fn drag_of_held(&mut self, key: &NodeKey, point: Point) -> Result<DragMove, HarnessError> {
        let (button, modifiers) = self
            .held_button
            .as_ref()
            .map_or_else(Default::default, |held| (held.button, held.modifiers));
        let (x, y, (width, height)) = self.local_and_size(key, point)?;
        let drag = DragMove {
            button,
            x,
            y,
            width,
            height,
            modifiers,
            held: self.held_modifiers,
            clicks: 1,
            ..DragMove::default()
        };
        self.since_press(key, point, drag)
    }

    /// A node that left the tree hands the press to its nearest ancestor that takes presses of the button.
    fn keep_held_alive(&mut self) {
        let Some(held) = &self.held_button else {
            return;
        };
        if self.runtime.node().find(&held.key).is_some() {
            return;
        }
        let heir = held
            .around
            .iter()
            .find(|key| self.takes_button(key, held.button))
            .cloned();
        match (heir, &mut self.held_button) {
            (Some(heir), Some(held)) => held.key = heir,
            _ => self.held_button = None,
        }
    }
}
