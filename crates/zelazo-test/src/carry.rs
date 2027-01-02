//! What a node that `Element::carries` drags over the window: the nodes under the pointer that listen for it
//! (`Element::on_drag_over`) hear it come, land and leave.

use zelazo_app::{Carried, CarriedOver, DRAG_REST_MS, DragOver, EventData, Offered};
use zelazo_ir::{Cursor, EventKind, NodeKey, NodeMark};
use zelazo_layout::Point;

use crate::{cause::Reason, error::HarnessError, harness::HarnessCore, pointer::Aim};

/// How far the pointer goes from where it went down before the press is a drag: a hand that shakes still clicks.
const SLOP: f32 = 4.0;

/// A press on a node that carries something.
pub(crate) struct Carry {
    from: NodeKey,
    start: Point,
    moving: bool,
    /// It can be let go on the node it comes from (`Element::carries_within`).
    within: bool,
    /// The node scrolls the box it is in when the drag is held at its edge (`Element::drag_scrolls_at_edges`), also once
    /// that scrolling took the node itself out of the view.
    scrolls: bool,
    /// The node told last that this is over it.
    over: Option<NodeKey>,
    /// That node wants nothing of this.
    refused: bool,
    rest: Option<Rest>,
}

/// The node that wants to know when this stays over it (`Element::on_drag_rest`).
struct Rest {
    over: NodeKey,
    /// `None` once it was told.
    due_ms: Option<u64>,
}

impl HarnessCore {
    /// The button went down on `pressed`: a drag from here on carries it.
    pub(crate) fn carry_start(&mut self, pressed: &NodeKey, aim: &Aim) -> Result<(), HarnessError> {
        let node = self.runtime.node().find(pressed);
        let Some(node) = node.filter(|node| node.listens.contains(EventKind::Carry)) else {
            return Ok(());
        };
        let within = node.marks.contains(NodeMark::CarriesWithin);
        let scrolls = node.listens.contains(EventKind::DragScroll);
        if let Some(start) = self.point_of(aim)? {
            self.carry = Some(Carry {
                from: pressed.clone(),
                start,
                moving: false,
                within,
                scrolls,
                over: None,
                refused: false,
                rest: None,
            });
        }
        Ok(())
    }

    pub(crate) fn carries(&self, key: &NodeKey) -> bool {
        let node = self.runtime.node().find(key);
        node.is_some_and(|node| node.listens.contains(EventKind::Carry))
    }

    /// Something is over the window, not only pressed.
    pub(crate) fn carrying(&self) -> bool {
        self.carry.as_ref().is_some_and(|carry| carry.moving)
    }

    /// The node under what is carried that takes it.
    pub(crate) fn carried_over(&self) -> Option<&NodeKey> {
        let carry = self.carry.as_ref().filter(|carry| carry.moving && !carry.refused)?;
        carry.over.as_ref()
    }

    /// The pointer's shape while something is carried: whether the node under it takes that.
    pub(crate) fn carry_cursor(&self) -> Option<Cursor> {
        let carry = self.carry.as_ref().filter(|carry| carry.moving)?;
        Some(if carry.refused {
            Cursor::NotAllowed
        } else {
            Cursor::Grabbing
        })
    }

    pub(crate) fn carry_scrolls(&self) -> bool {
        self.carry.as_ref().is_some_and(|carry| carry.moving && carry.scrolls)
    }

    /// The pointer moved with the button down, or what is under it moved.
    pub(crate) fn carry_move(&mut self, point: Point) -> Result<(), HarnessError> {
        let Some(carry) = &mut self.carry else {
            return Ok(());
        };
        let moved_before = carry.moving;
        carry.moving |= (point.x - carry.start.x).hypot(point.y - carry.start.y) >= SLOP;
        if !carry.moving {
            return Ok(());
        }
        let from = carry.from.clone();
        let (x, y) = self.in_view(point);
        let ui = self.runtime.ui_mut();
        let over = ui.carried.take().and_then(|carried| carried.over);
        ui.carried = Some(Carried {
            from: from.clone(),
            x,
            y,
            over,
        });
        self.dirty.add(Reason::Pointer);
        if !moved_before {
            // A view may take it or not by where it comes from.
            self.runtime.sync_view();
        }
        let mut target = self.carry_target(&from, point, EventKind::DragOver);
        if self.carry_leave(target.as_ref())? {
            // What was told may have changed the view.
            target = self.carry_target(&from, point, EventKind::DragOver);
        }
        let over = match &target {
            Some(target) => {
                let offered = self.offered(from, target, point)?;
                let (x, y) = (offered.x, offered.y);
                let taken = self.tell(target, &EventData::DragOver(DragOver::Over(offered)))?;
                taken.map(|_| CarriedOver {
                    key: target.clone(),
                    x,
                    y,
                })
            }
            None => None,
        };
        let refused = target.is_some() && over.is_none();
        if let Some(carried) = &mut self.runtime.ui_mut().carried {
            carried.over = over;
        }
        if let Some(carry) = &mut self.carry {
            carry.over = target;
            carry.refused = refused;
        }
        self.watch_rest(point);
        self.runtime.sync_view();
        Ok(())
    }

    /// The button went up at `point`; whether something was carried, so the release is no click.
    pub(crate) fn carry_drop(&mut self, point: Option<Point>) -> Result<bool, HarnessError> {
        let Some((from, over)) = self
            .carry
            .as_ref()
            .filter(|carry| carry.moving)
            .map(|carry| (carry.from.clone(), carry.over.clone()))
        else {
            self.carry = None;
            return Ok(false);
        };
        if let Some(to) = point
            && (self.pointer != point || self.carry_target(&from, to, EventKind::DragOver) != over)
        {
            self.carry_move(to)?;
        }
        let Some(carry) = self.carry.take() else {
            return Ok(true);
        };
        self.runtime.ui_mut().carried = None;
        if let (Some(target), Some(point)) = (carry.over, point)
            && self.runtime.node().find(&target).is_some()
        {
            let offered = self.offered(carry.from, &target, point)?;
            self.tell(&target, &EventData::DragOver(DragOver::Dropped(offered)))?;
        }
        self.dirty.add(Reason::Pointer);
        Ok(true)
    }

    /// The drag ended without a release (Escape, the pointer left the window, the system took the touch); whether there
    /// was one.
    pub(crate) fn carry_cancel(&mut self) -> bool {
        let moving = self.carrying();
        if moving {
            // The node is there: `carry_leave` looks first.
            drop(self.carry_leave(None));
            self.runtime.ui_mut().carried = None;
            self.dirty.add(Reason::Pointer);
        }
        self.carry = None;
        moving
    }

    /// Tells the node this was over that it is not any more, unless it still is; whether it was told.
    fn carry_leave(&mut self, target: Option<&NodeKey>) -> Result<bool, HarnessError> {
        let before = self.carry.as_mut().and_then(|carry| carry.over.take());
        if let Some(before) = before.filter(|before| Some(before) != target)
            && self.runtime.node().find(&before).is_some()
        {
            self.tell(&before, &EventData::DragOver(DragOver::Left))?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Counts from now for the node under the pointer that wants to know when this stays over it, unless it was that one
    /// already.
    fn watch_rest(&mut self, point: Point) {
        let Some(from) = self.carry.as_ref().map(|carry| carry.from.clone()) else {
            return;
        };
        let over = self.carry_target(&from, point, EventKind::DragRest);
        let due_ms = Some(self.runtime.clock().now_ms().saturating_add(DRAG_REST_MS));
        if let Some(carry) = &mut self.carry
            && carry.rest.as_ref().map(|rest| &rest.over) != over.as_ref()
        {
            carry.rest = over.map(|over| Rest { over, due_ms });
        }
    }

    pub(crate) fn next_drag_rest_ms(&self) -> Option<u64> {
        self.carry.as_ref()?.rest.as_ref()?.due_ms
    }

    /// Tells the node that what is carried has stayed over it, once the clock is there.
    pub(crate) fn end_drag_rest(&mut self) -> Result<(), HarnessError> {
        let now = self.runtime.clock().now_ms();
        let rest = self.carry.as_mut().and_then(|carry| carry.rest.as_mut());
        let Some(rest) = rest.filter(|rest| rest.due_ms.is_some_and(|due| due <= now)) else {
            return Ok(());
        };
        rest.due_ms = None;
        let over = rest.over.clone();
        if !self.handles(&over, EventKind::DragRest) {
            return Ok(());
        }
        self.tell(&over, &EventData::DragRest)?;
        self.runtime.sync_view();
        // What opened may lie under the pointer now.
        match self.pointer {
            Some(point) => self.carry_move(point),
            None => Ok(()),
        }
    }

    /// The nearest node at the point, or above it, that listens for `kind`, outside of the node this comes from unless that
    /// takes its own.
    fn carry_target(&mut self, from: &NodeKey, point: Point, kind: EventKind) -> Option<NodeKey> {
        let top = self
            .layout()
            .ok()?
            .hit_chain(point)
            .first()
            .map(|top| top.key.clone())?;
        let within = self.carry.as_ref().is_some_and(|carry| carry.within);
        let line = self.lineage(&top);
        line.into_iter()
            .take_while(|node| within || node.key != *from)
            .filter(|node| node.listens.contains(kind) && !node.state.disabled)
            .last()
            .map(|node| node.key.clone())
    }

    fn offered(&mut self, from: NodeKey, target: &NodeKey, point: Point) -> Result<Offered, HarnessError> {
        let (x, y, (width, height)) = self.local_and_size(target, point)?;
        Ok(Offered {
            from,
            x,
            y,
            width,
            height,
            held: self.held_modifiers,
        })
    }
}
