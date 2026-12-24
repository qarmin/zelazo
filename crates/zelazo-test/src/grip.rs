use zelazo_ir::{EventKind, Node, NodeKey, Pan};
use zelazo_layout::Point;

use crate::harness::HarnessCore;

impl HarnessCore {
    /// Whether `point` lies on a grip in `pressed`.
    pub(crate) fn on_grip(&mut self, pressed: &NodeKey, point: Point) -> bool {
        let mut grips = Vec::new();
        for child in self.runtime.node().find(pressed).iter().flat_map(|node| &node.children) {
            collect_grips(child, &mut grips);
        }
        grips.iter().any(|key| {
            self.local_and_size(key, point)
                .is_ok_and(|(x, y, (width, height))| (0.0..=width).contains(&x) && (0.0..=height).contains(&y))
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
