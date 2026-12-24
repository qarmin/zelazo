//! `EventKind::Hover`: a node hears the pointer come onto it or anything inside it, and leave them all.

use zelazo_app::EventData;
use zelazo_ir::{EventKind, Node, NodeKey};

use crate::{cause::Reason, harness::HarnessCore};

impl HarnessCore {
    /// The topmost node at the pointer when it is the hovered node, inside it, or nothing is hovered; else the
    /// hovered node, which a selector by key names without moving the remembered point.
    pub(crate) fn under_pointer(&self, hover: Option<NodeKey>) -> Option<NodeKey> {
        let (Some(point), Some(layout)) = (self.pointer, self.hit_layout()) else {
            return hover;
        };
        let Some(top) = layout.hit_test(point) else {
            return hover;
        };
        let inside = |key: &NodeKey| {
            layout
                .get(key)
                .is_some_and(|hovered| top.path.idx().starts_with(hovered.path.idx()))
        };
        match hover {
            Some(key) if !inside(&key) => Some(key),
            _ => Some(top.key.clone()),
        }
    }

    /// Something is done with `reason`: the tooltip that shows goes, until the pointer or the focus comes again.
    pub(crate) fn close_hints(&mut self, reason: Reason) {
        let closed = self.runtime.dismiss_hints();
        self.dirty.add_if(closed, reason);
    }

    /// The nodes from the root down to `key`; none when the view has no such node. The last layout gives the way without a
    /// walk over the whole view, unless that changed after it.
    pub(crate) fn lineage(&self, key: &NodeKey) -> Vec<&Node> {
        let root = self.runtime.node();
        let laid = self.rendered.as_ref().and_then(|rendered| rendered.layout.get(key));
        let idx = laid.map(|placed| placed.path.idx());
        match idx.filter(|idx| root.at_idx(idx).is_some_and(|node| node.key == *key)) {
            Some(idx) => (0..=idx.len())
                .filter_map(|depth| root.at_idx(idx.get(..depth)?))
                .collect(),
            None => root.lineage(key),
        }
    }

    /// Where the pointer rests for a hint: `top` is the topmost node under it. Whether a hint that shows goes.
    pub(crate) fn point_at_hint(&mut self, top: Option<&NodeKey>) -> bool {
        if !self.runtime.view_reads_hints() {
            return false;
        }
        let over = top.and_then(|top| self.runtime.hint_in(&self.lineage(top)));
        let busy = self.tracker.pressed().is_some() || self.held_button.is_some();
        self.runtime.point_at_hint(over, busy)
    }

    /// The hovered node and its ancestors that listen for hover, from the node outwards.
    fn hover_listeners(&self, hovered: Option<&NodeKey>) -> Vec<NodeKey> {
        let Some(hovered) = hovered else {
            return Vec::new();
        };
        let line = self.lineage(hovered);
        line.into_iter()
            .rev()
            .filter(|node| node.listens.contains(EventKind::Hover))
            .map(|node| node.key.clone())
            .collect()
    }

    /// Tells the listeners the pointer left (innermost first), then those it came onto (outermost first).
    pub(crate) fn tell_hover(&mut self, new: Option<&NodeKey>) {
        let entered = self.hover_listeners(new);
        let left = std::mem::replace(&mut self.hovering, entered.clone());
        let told = left
            .iter()
            .filter(|key| !entered.contains(key))
            .map(|key| (key.clone(), false))
            .chain(
                entered
                    .iter()
                    .rev()
                    .filter(|key| !left.contains(key))
                    .map(|key| (key.clone(), true)),
            )
            .collect::<Vec<_>>();
        for (key, over) in told {
            // A node an earlier message removed hears nothing.
            if self.runtime.node().find(&key).is_some() && self.dispatch(&key, &EventData::Hover(over)).is_ok() {
                self.dirty.add(Reason::Pointer);
            }
        }
    }
}
