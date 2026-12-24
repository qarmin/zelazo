//! Zoom gestures: two fingers spread or pinched, a touchpad pinch, the wheel turned with Ctrl. The nearest node at the
//! point, or above it, that listens for them (`Element::on_pinch`) hears every step.

use zelazo_app::{AnyMsg, EventData, Pinch};
use zelazo_ir::{EventKind, NodeKey};
use zelazo_layout::Point;

use crate::{cause::Reason, error::HarnessError, harness::HarnessCore, selector::Selector};

impl HarnessCore {
    /// One step of a zoom gesture by `scale` (above 1 spreads, below 1 pinches) around the target: its middle, or the
    /// point. Returns the message of the node that heard it, `None` when no node there listens for pinches. Each step
    /// looks for its node in a frame laid out after the step before, so a scroll that step asked for is in place.
    pub fn pinch(&mut self, selector: impl Into<Selector>, scale: f32) -> Result<Option<AnyMsg>, HarnessError> {
        self.pinch_turn(selector, scale, 0.0)
    }

    /// One step of a rotate gesture by `rotation` radians (positive clockwise): [`Self::pinch`] with a turn and no zoom.
    pub fn rotate(&mut self, selector: impl Into<Selector>, rotation: f32) -> Result<Option<AnyMsg>, HarnessError> {
        self.pinch_turn(selector, 1.0, rotation)
    }

    /// One step of a gesture that zooms by `scale` and turns by `rotation` radians at once, as two fingers do.
    pub fn pinch_turn(
        &mut self,
        selector: impl Into<Selector>,
        scale: f32,
        rotation: f32,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        let (x, y) = self.window_point(selector.into())?;
        let point = Point { x, y };
        let Some(key) = self.pinch_listener(point)? else {
            return Ok(None);
        };
        let (x, y, (width, height)) = self.local_and_size(&key, point)?;
        let pinch = Pinch {
            x,
            y,
            scale,
            rotation,
            width,
            height,
        };
        let msg = self.dispatch(&key, &EventData::Pinch(pinch))?;
        self.dirty.add(Reason::Pointer);
        Ok(Some(msg))
    }

    /// Whether a node at this window point listens for pinches: where Ctrl and the wheel zoom instead of scrolling.
    pub fn pinches_at(&mut self, x: f32, y: f32) -> bool {
        self.pinch_listener(Point { x, y }).ok().flatten().is_some()
    }

    /// Whether the node under this window point asks for the plain wheel to zoom (`Element::wheel_zooms`) and for
    /// Ctrl + wheel to scroll.
    pub fn wheel_zooms_at(&mut self, x: f32, y: f32) -> bool {
        let Ok(Some(key)) = self.pinch_listener(Point { x, y }) else {
            return false;
        };
        self.runtime
            .node()
            .find(&key)
            .is_some_and(|node| node.listens.contains(EventKind::WheelZoom))
    }

    fn pinch_listener(&mut self, point: Point) -> Result<Option<NodeKey>, HarnessError> {
        let Some(top) = self.layout()?.hit_test(point).map(|top| top.key.clone()) else {
            return Ok(None);
        };
        let root = self.runtime.node();
        Ok(root
            .lineage(&top)
            .into_iter()
            .rev()
            .find(|node| node.listens.contains(EventKind::Pinch))
            .map(|node| node.key.clone()))
    }

    /// The window point of a selector: the point itself, or the middle of the node.
    pub(crate) fn window_point(&mut self, selector: Selector) -> Result<(f32, f32), HarnessError> {
        Ok(match selector {
            Selector::Point(x, y) => (x, y),
            Selector::At(key, x, y) => self.point_in(&key, x, y)?,
            other => {
                let rect = self.rect(other)?;
                (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
            }
        })
    }
}
