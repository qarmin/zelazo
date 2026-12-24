//! What a node that `Element::carries` drags over the window: the nodes under the pointer that listen for it
//! (`Element::on_drag_over`) hear it come, land and leave.

use zelazo_app::{Carried, DragOver, EventData, Offered};
use zelazo_ir::{Cursor, EventKind, NodeKey};
use zelazo_layout::Point;

use crate::{cause::Reason, error::HarnessError, harness::HarnessCore, pointer::Aim};

/// How far the pointer goes from where it went down before the press is a drag: a hand that shakes still clicks.
const SLOP: f32 = 4.0;

/// A press on a node that carries something.
pub(crate) struct Carry {
    from: NodeKey,
    start: Point,
    moving: bool,
    /// The node scrolls the box it is in when the drag is held at its edge (`Element::drag_scrolls_at_edges`), also once
    /// that scrolling took the node itself out of the view.
    scrolls: bool,
    /// The node told last that this is over it.
    over: Option<NodeKey>,
    /// That node wants nothing of this.
    refused: bool,
}

impl HarnessCore {
    /// The button went down on `pressed`: a drag from here on carries it.
    pub(crate) fn carry_start(&mut self, pressed: &NodeKey, aim: &Aim) -> Result<(), HarnessError> {
        let listens = self.runtime.node().find(pressed).map(|node| node.listens);
        let Some(listens) = listens.filter(|listens| listens.contains(EventKind::Carry)) else {
            return Ok(());
        };
        if let Some(start) = self.point_of(aim)? {
            self.carry = Some(Carry {
                from: pressed.clone(),
                start,
                moving: false,
                scrolls: listens.contains(EventKind::DragScroll),
                over: None,
                refused: false,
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
        carry.moving |= (point.x - carry.start.x).hypot(point.y - carry.start.y) >= SLOP;
        if !carry.moving {
            return Ok(());
        }
        let from = carry.from.clone();
        let (x, y) = self.in_view(point);
        self.runtime.ui_mut().carried = Some(Carried {
            from: from.clone(),
            x,
            y,
        });
        self.dirty.add(Reason::Pointer);
        let mut target = self.carry_target(&from, point);
        if self.carry_leave(target.as_ref())? {
            // What was told may have changed the view.
            target = self.carry_target(&from, point);
        }
        let refused = if let Some(target) = &target {
            let offered = self.offered(from, target, point)?;
            self.tell(target, &EventData::DragOver(DragOver::Over(offered)))?
                .is_none()
        } else {
            false
        };
        if let Some(carry) = &mut self.carry {
            carry.over = target;
            carry.refused = refused;
        }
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
            && (self.pointer != point || self.carry_target(&from, to) != over)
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

    /// The nearest node at the point, or above it, that listens for what is dragged over it, outside of the node it
    /// comes from.
    fn carry_target(&mut self, from: &NodeKey, point: Point) -> Option<NodeKey> {
        let top = self
            .layout()
            .ok()?
            .hit_chain(point)
            .first()
            .map(|top| top.key.clone())?;
        let line = self.lineage(&top);
        line.into_iter()
            .take_while(|node| node.key != *from)
            .filter(|node| node.listens.contains(EventKind::DragOver) && !node.state.disabled)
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
