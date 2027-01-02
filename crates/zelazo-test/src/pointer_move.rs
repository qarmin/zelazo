//! The pointer moving over a node with no button down (`Element::on_pointer_move`).

use zelazo_app::{EventData, PointerMove};
use zelazo_ir::{EventKind, NodeKey};
use zelazo_layout::Point;
use zelazo_scene::scroll_bars_follow_pointer;

use crate::{HarnessError, cause::Reason, harness::HarnessCore};

impl HarnessCore {
    /// Whether a node at this point of the last frame hears the pointer move over it: a window then sums the moves of a
    /// frame, since each may change the view.
    pub fn hears_moves_at(&self, x: f32, y: f32) -> bool {
        self.move_listener(Point { x, y }).is_some()
    }

    fn move_listener(&self, point: Point) -> Option<NodeKey> {
        self.hit_layout()?
            .hit_chain(point)
            .iter()
            .find(|placed| self.handles(&placed.key, EventKind::PointerMove))
            .map(|placed| placed.key.clone())
    }

    /// The pointer moved to `(x, y)` over the node it hovered already.
    pub fn pointer_moved_within(&mut self, x: f32, y: f32) -> Result<(), HarnessError> {
        let point = Point { x, y };
        if self.middle_scroll_to(point) {
            return Ok(());
        }
        if self.pointer.replace(point) == Some(point) {
            return Ok(());
        }
        if self.runtime.view_reads_hints() {
            let top = self.under_pointer(self.runtime.ui().hover.clone());
            if self.point_at_hint(top.as_ref()) {
                self.runtime.sync_view();
                self.dirty.add(Reason::Pointer);
            }
        }
        if let Some(key) = self.runtime.ui().hover.clone()
            && self.runtime.view_reads_pointer_over(&key)
        {
            self.runtime.ui_mut().pointer = self.local(&key, point).ok();
            if self.runtime.sync_view() {
                self.dirty.add(Reason::Pointer);
            }
        }
        // Where nothing is hovered (a list of plain texts, a scroll bar) the pointer still comes into what scrolls.
        if scroll_bars_follow_pointer(self.runtime.theme()) {
            let under = self.under_pointer(self.runtime.ui().hover.clone());
            let entered = self.enter_scroller(under.as_ref());
            self.dirty.add_if(entered, Reason::Pointer);
        }
        self.tell_move(point)
    }

    pub(crate) fn tell_move(&mut self, point: Point) -> Result<(), HarnessError> {
        if self.tracker.pressed().is_some() || self.held_button.is_some() {
            return Ok(());
        }
        let Some(key) = self.move_listener(point) else {
            return Ok(());
        };
        let (x, y, (width, height)) = self.local_and_size(&key, point)?;
        let moved = PointerMove {
            x,
            y,
            width,
            height,
            modifiers: self.held_modifiers,
        };
        let before = self.dirty;
        if self.tell(&key, &EventData::PointerMove(moved))?.is_none() {
            self.dirty = before;
        }
        Ok(())
    }
}
