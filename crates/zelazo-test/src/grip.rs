use zelazo_ir::{EventKind, Node, NodeKey, Pan};
use zelazo_layout::Point;

use crate::harness::HarnessCore;

impl HarnessCore {
    /// How far `point` is from the middle of the grip in `pressed` it lies on.
    pub(crate) fn grip_offset(&mut self, pressed: &NodeKey, point: Option<Point>) -> Option<(f32, f32)> {
        let point = point?;
        let mut grips = Vec::new();
        for child in &self.runtime.node().find(pressed)?.children {
            collect_grips(child, &mut grips);
        }
        // The last one is drawn on top.
        grips.into_iter().rev().find_map(|key| {
            let (x, y, (width, height)) = self.local_and_size(&key, point).ok()?;
            let on_it = (0.0..=width).contains(&x) && (0.0..=height).contains(&y);
            on_it.then_some((x - width / 2.0, y - height / 2.0))
        })
    }
}

/// A node in between that hears a drag itself has its own grips.
fn collect_grips(node: &Node, grips: &mut Vec<NodeKey>) {
    if node.pan == Pan::Grip {
        grips.push(node.key.clone());
    }
    if !node.listens.contains(EventKind::Drag) {
        for child in &node.children {
            collect_grips(child, grips);
        }
    }
}
