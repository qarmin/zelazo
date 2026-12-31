//! Which boxes a drag scrolls.

use zelazo_ir::{NodeKey, Pan};
use zelazo_layout::{NodeLayout, Point};

use super::{Panning, along, scroll_pan};
use crate::{error::HarnessError, harness::HarnessCore};

impl HarnessCore {
    /// The boxes under `point` that scroll, innermost first.
    pub(super) fn scrolling_boxes(&self, point: Point) -> Vec<NodeKey> {
        self.hit_layout().map_or_else(Vec::new, |layout| {
            let scrolls = |placed: &&NodeLayout| {
                let range = placed.scroll_range();
                range.width > 0.0 || range.height > 0.0
            };
            let boxes = layout.hit_chain(point).into_iter().filter(scrolls);
            boxes.map(|placed| placed.key.clone()).collect()
        })
    }

    /// Moves the innermost of `boxes` that can still go by `by`, an elastic one also past its end; with `asked_only`
    /// only a box that asked to be dragged. Returns the box that moved.
    pub(super) fn pan_boxes(
        &mut self,
        boxes: &[NodeKey],
        by: (f32, f32),
        asked_only: bool,
    ) -> Result<Option<NodeKey>, HarnessError> {
        let (elastic, left) = self.elastic_drag(boxes, by)?;
        if left == (0.0, 0.0) {
            return Ok(elastic);
        }
        for key in boxes {
            let range = self.hit_layout().and_then(|layout| {
                let placed = layout.get(key)?;
                let asked = !asked_only || scroll_pan(self.runtime.node(), placed).is_some();
                asked.then(|| placed.scroll_range())
            });
            if let Some(range) = range
                && self.scroll_if_moves(key, left, (range.width, range.height))?.is_some()
            {
                return Ok(Some(key.clone()));
            }
        }
        Ok(elastic)
    }

    /// Whether a finger that went by `by` from the press goes across the only way the pressed node is dragged, where
    /// something scrolls that way; any way counts as across for a node that yields to what scrolls. `None` where there is nothing to decide: a mouse, a drag under way, a node dragged any way.
    pub(super) fn drag_across(&mut self, pan: &Panning, (dx, dy): (f32, f32)) -> Option<bool> {
        if !self.drag_scroll || self.dragged {
            return None;
        }
        let pressed = self.tracker.pressed()?.clone();
        let axis = match self.runtime.node().find(&pressed)?.pan.clone() {
            Pan::Along(axis) => axis,
            Pan::Value(value) => value.axis,
            // Taken by its grip it is the node that is meant.
            Pan::Yields if self.on_grip(&pressed, pan.from) => return None,
            Pan::Yields => return (!self.scrolling_boxes(pan.from).is_empty()).then_some(true),
            _ => return None,
        };
        let layout = self.hit_layout()?;
        let scrolls_across = layout.hit_chain(pan.from).iter().any(|placed| {
            let range = placed.scroll_range();
            along(axis, range.height as f32, range.width as f32) > 0.0
        });
        scrolls_across.then(|| along(axis, dy, dx).abs() > along(axis, dx, dy).abs())
    }

    /// Boxes under `point` scroll along one axis only, and not the same one: a horizontal row inside a vertical list.
    pub(super) fn scroll_axes_differ(&self, point: Point) -> bool {
        self.hit_layout().is_some_and(|layout| {
            let (mut across, mut down) = (false, false);
            for placed in layout.hit_chain(point) {
                let range = placed.scroll_range();
                across |= range.width > 0.0 && range.height <= 0.0;
                down |= range.height > 0.0 && range.width <= 0.0;
            }
            across && down
        })
    }

    pub(super) fn panned_box_under(&self, point: Point) -> bool {
        self.hit_layout().is_some_and(|layout| {
            let root = self.runtime.node();
            layout.hit_chain(point).iter().any(|placed| {
                let range = placed.scroll_range();
                (range.width > 0.0 || range.height > 0.0) && scroll_pan(root, placed).is_some()
            })
        })
    }
}
