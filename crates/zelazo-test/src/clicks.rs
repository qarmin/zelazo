//! The pointer as a test moves it: hover, press, release, clicks and drags.

use zelazo_app::{AnyMsg, DragMove, EventData, Modifiers, PointerButton};
use zelazo_ir::{EventKind, NodeKey};
use zelazo_layout::Point;

use crate::{HarnessError, cause::Reason, harness::HarnessCore, pointer::Aim, selector::Selector};

/// Which press in a row a press is for the node it lands on: a window counts them by time and place only, so the second
/// of two quick ones may land on what the first one brought under the pointer.
#[derive(Debug, Default)]
pub(crate) struct ClicksInRow {
    /// What the last press landed on, if there was one.
    last: Option<Option<NodeKey>>,
    /// How many presses of this row landed on something else.
    elsewhere: u8,
}

impl ClicksInRow {
    pub fn press(&mut self, on: Option<&NodeKey>, clicks: u8) -> u8 {
        let same = self.last.as_ref().is_none_or(|last| last.as_ref() == on);
        if clicks <= 1 {
            self.elsewhere = 0;
        } else if !same {
            self.elsewhere = clicks - 1;
        }
        self.last = Some(on.cloned());
        clicks.saturating_sub(self.elsewhere).max(1)
    }
}

impl HarnessCore {
    /// The node the pointer at `(x, y)` hovers: what a press there would land on, except that a scroll bar is
    /// no node's, so nothing behind it lights up.
    pub fn hovered_at(&mut self, x: f32, y: f32) -> Result<Option<NodeKey>, HarnessError> {
        if self.on_scroll_bar(Point { x, y })? {
            return Ok(None);
        }
        self.interactive_at(x, y)
    }

    /// The nodes under a point of the last frame, the topmost first, then what it is inside of; with where each is drawn.
    pub fn nodes_at(&self, x: f32, y: f32) -> Vec<(NodeKey, zelazo_layout::Rect)> {
        let Some(layout) = self.hit_layout() else {
            return Vec::new();
        };
        let chain = layout.hit_chain(Point { x, y }).into_iter();
        chain.map(|placed| (placed.key.clone(), placed.rect)).collect()
    }

    pub fn hover(&mut self, selector: impl Into<Selector>) -> Result<(), HarnessError> {
        let mut aim = self.aim(selector)?;
        if let Some(point) = aim.point
            && self.middle_scroll_to(point)
        {
            return Ok(());
        }
        if let Some(point) = aim.point
            && self.on_scroll_bar(point)?
        {
            aim.target = None;
        }
        if let Some(point) = aim.point
            && self.crosses(point)
        {
            self.pointer = Some(point);
            return Ok(());
        }
        self.tracker.pointer_move(aim.target.as_ref());
        let before = self.pointer;
        if aim.point.is_some() {
            self.pointer = aim.point;
        }
        if aim.point.is_none() || before != aim.point {
            self.note_pointed_item(aim.target.as_ref());
        }
        self.sync_pointer();
        match self.point_of(&aim)? {
            Some(point) if aim.point.is_none() || before != aim.point => self.tell_move(point),
            _ => Ok(()),
        }
    }

    pub fn pointer_leave(&mut self) {
        // The button held tells where the pointer is outside the window too.
        if self.middle_scroll_held() {
            return;
        }
        self.lose_press();
    }

    /// The press is taken away (the system took the touch, a second finger began a pinch): nothing is clicked, a pan
    /// stops where it is without gliding on, and nothing stays pressed or hovered.
    pub fn cancel_press(&mut self) {
        self.take_press_away();
    }

    /// Puts the button down: a focusable node (or the one it forwards focus to) takes the focus, and a node that
    /// listens for `PointerDown` is told where it was touched.
    pub fn press_down(&mut self, selector: impl Into<Selector>) -> Result<(), HarnessError> {
        let aim = self.aim(selector)?;
        self.ensure_reachable(&aim)?;
        self.pointer_down(&aim, Modifiers::NONE, 1)
    }

    /// Releases over `selector`; a release over the node that was pressed is a click and returns its message, a
    /// `DoublePress` after the second press in a row on a node that handles one.
    pub fn release(&mut self, selector: impl Into<Selector>) -> Result<Option<AnyMsg>, HarnessError> {
        let aim = self.aim(selector)?;
        self.pointer_up_counted(&aim)
    }

    /// Moves the pointer onto a node, presses and releases it: focus moves to it and its press handler runs.
    pub fn click(&mut self, selector: impl Into<Selector>) -> Result<Option<AnyMsg>, HarnessError> {
        self.click_with(selector, Modifiers::NONE)
    }

    /// A click with keys held, such as Shift to extend a selection.
    pub fn click_with(
        &mut self,
        selector: impl Into<Selector>,
        modifiers: Modifiers,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        let aim = self.aim(selector)?;
        self.ensure_reachable(&aim)?;
        self.tracker.pointer_move(aim.target.as_ref());
        self.pointer_down(&aim, modifiers, 1)?;
        self.pointer_up(&aim)
    }

    /// Puts the button down as the `clicks`-th press in a row (2 is the press of a double click), with keys held.
    /// This is what a window sends; `press_down` is the plain first press. The presses in a row that landed on another
    /// node do not count.
    pub fn press_at(
        &mut self,
        selector: impl Into<Selector>,
        modifiers: Modifiers,
        clicks: u8,
    ) -> Result<(), HarnessError> {
        let aim = self.aim(selector)?;
        self.ensure_reachable(&aim)?;
        self.tracker.pointer_move(aim.target.as_ref());
        self.pointer_down(&aim, modifiers, clicks.max(1))
    }

    fn pointer_up_counted(&mut self, aim: &Aim) -> Result<Option<AnyMsg>, HarnessError> {
        if self.release_scroll_bar() {
            return Ok(None);
        }
        // A pan or a hold ends in `pointer_up`, which also gives a finger's text field its caret or selection.
        if self.pan_moving() || self.runtime.hold_started() {
            return self.pointer_up(aim);
        }
        let double = aim.target.as_ref().is_some_and(|key| {
            self.press_clicks == 2 && self.tracker.pressed() == Some(key) && self.handles(key, EventKind::DoublePress)
        });
        self.pointer_up_as(aim, double)
    }

    /// Clicks `clicks` times in a row on the same spot, as a double (2) or triple (3) click. Every press tells its
    /// number to a node that listens for `PointerDown`; the second release is a `DoublePress` for a node that
    /// handles one, every other release an ordinary click. Returns the message of the last release.
    pub fn click_times(&mut self, selector: impl Into<Selector>, clicks: u8) -> Result<Option<AnyMsg>, HarnessError> {
        let aim = self.aim(selector)?;
        self.ensure_reachable(&aim)?;
        self.tracker.pointer_move(aim.target.as_ref());
        let mut last = None;
        for number in 1..=clicks.max(1) {
            self.pointer_down(&aim, Modifiers::NONE, number)?;
            last = self.pointer_up_counted(&aim)?;
        }
        Ok(last)
    }

    pub fn double_click(&mut self, selector: impl Into<Selector>) -> Result<Option<AnyMsg>, HarnessError> {
        self.click_times(selector, 2)
    }

    /// Moves the pointer to a window point with the button held: the pressed node gets a `Drag` when it listens for
    /// one, wherever the pointer is now. Returns that message.
    pub fn drag_to(&mut self, x: f32, y: f32) -> Result<Option<AnyMsg>, HarnessError> {
        if self.held_button.is_some() {
            return self.drag_held(Point { x, y });
        }
        if self.drag_scroll_bar(Point { x, y })? || self.pan_move(Point { x, y })? {
            return Ok(None);
        }
        let over = self.interactive_at(x, y)?;
        self.tracker.pointer_move(over.as_ref());
        self.keep_press_alive();
        // The new point first: what is told about the pointer coming and going is decided from where it is.
        let previous = self.pointer.replace(Point { x, y });
        self.sync_pointer();
        self.carry_move(Point { x, y })?;
        let Some(pressed) = self.tracker.pressed().cloned() else {
            return Ok(None);
        };
        if self.text_move_to(Point { x, y })? {
            return Ok(None);
        }
        let pressed = self.text_around_link(&pressed, Point { x, y })?.unwrap_or(pressed);
        if !self.is_carried(&pressed) {
            // A row that its list scrolled away while it is carried.
            if self.carrying() {
                self.watch_edges(&pressed);
                return Ok(None);
            }
            // A finger on a text field has not touched its caret yet: its jitter selects nothing.
            if self.late_focus.as_ref().is_some_and(|late| late.key == pressed) {
                return Ok(None);
            }
            if self.drag_text_caret(&pressed, Point { x, y })? {
                self.watch_edges(&pressed);
            }
            return Ok(None);
        }
        // The press of a finger that waited to be a tap or a pan is a drag now, and comes before its first move.
        if let Some(late) = self.late_down.take() {
            self.tell_late_down(&late)?;
        }
        let (local_x, local_y, (width, height)) = self.local_and_size(&pressed, Point { x, y })?;
        let (dx, dy) = previous.map_or((0.0, 0.0), |from| (x - from.x, y - from.y));
        self.note_drag_step(dx, dy);
        let drag = DragMove {
            x: local_x,
            y: local_y,
            dx,
            dy,
            width,
            height,
            modifiers: self.press_modifiers,
            held: self.held_modifiers,
            started: !self.dragged,
            button: PointerButton::Primary,
            clicks: self.press_clicks,
            ..DragMove::default()
        };
        let drag = self.since_press(&pressed, Point { x, y }, drag)?;
        self.dragged = true;
        self.dirty.add(Reason::Pointer);
        let sent = if self.handles(&pressed, EventKind::Drag) {
            self.tell(&pressed, &EventData::Drag(drag))
        } else {
            Ok(None)
        };
        self.watch_edges(&pressed);
        sent
    }

    /// Whether a move with the button held on the node is a drag of it: it hears the moves, or only where they end,
    /// or it is carried to other nodes.
    pub(crate) fn is_carried(&self, key: &NodeKey) -> bool {
        self.handles(key, EventKind::Drag) || self.handles(key, EventKind::Drop) || self.carries(key)
    }

    /// Puts a finger down on `from`: a node named by key or index, refused when covered, in its centre, so what
    /// pans under it (a list, a tumbler) moves with the finger as it does under a point. Returns where.
    pub(crate) fn finger_down(&mut self, from: impl Into<Selector>) -> Result<Point, HarnessError> {
        let from = from.into();
        let aim = self.aim(from.clone())?;
        self.ensure_reachable(&aim)?;
        let start = self
            .point_of(&aim)?
            .ok_or_else(|| HarnessError::NoSuchNode(from.to_string()))?;
        self.press_down(Selector::Point(start.x, start.y))?;
        Ok(start)
    }

    /// [`HarnessCore::drag`] with another button than the main one, for a node that takes it (`Element::pressed_by`).
    pub fn drag_with(
        &mut self,
        button: PointerButton,
        from: impl Into<Selector>,
        to: impl Into<Selector>,
    ) -> Result<(), HarnessError> {
        if button == PointerButton::Primary {
            return self.drag(from, to);
        }
        self.button_down(from, button, Modifiers::NONE)?;
        let to = self.aim(to)?;
        if let Some(point) = self.point_of(&to)? {
            self.drag_to(point.x, point.y)?;
        }
        self.let_go(None).map(drop)
    }

    /// [`HarnessCore::drag_to`] over a node (its middle) or a point, the button still held: a drag seen on its way.
    pub fn drag_over(&mut self, target: impl Into<Selector>) -> Result<(), HarnessError> {
        let target = target.into();
        let aim = self.aim(target.clone())?;
        let point = self
            .point_of(&aim)?
            .ok_or_else(|| HarnessError::NoSuchNode(target.to_string()))?;
        self.drag_to(point.x, point.y).map(drop)
    }

    /// Presses at `from`, moves to `to` and releases there. A node named by key or index is touched in its centre.
    pub fn drag(&mut self, from: impl Into<Selector>, to: impl Into<Selector>) -> Result<(), HarnessError> {
        self.finger_down(from)?;
        let to = self.aim(to)?;
        if let Some(point) = self.point_of(&to)? {
            self.drag_to(point.x, point.y)?;
        }
        let over = match self.pointer {
            Some(point) => Aim {
                target: self.interactive_at(point.x, point.y)?,
                point: Some(point),
                part: None,
            },
            None => to,
        };
        self.pointer_up(&over)?;
        Ok(())
    }
}
