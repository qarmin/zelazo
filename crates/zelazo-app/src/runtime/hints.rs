//! The pointer and the focus over nodes with a hint (`ViewCx::shows_hint`).

use zelazo_ir::NodeKey;

use super::{App, Runtime};

impl<A: App> Runtime<A> {
    /// Whether the last build asked whether the hint of any node shows.
    pub fn view_reads_hints(&self) -> bool {
        self.cx.reads_hints()
    }

    /// The pointer moved and `top` is the topmost node under it now; `busy` while it holds something down. Returns
    /// whether that may change what the view shows.
    pub fn point_at_hint(&mut self, top: Option<&NodeKey>, busy: bool) -> bool {
        let over = top.and_then(|top| self.hinted_around(top));
        let before = self.ui.hints.clone();
        self.ui.hints.pointed(over, busy, self.clock.now_ms());
        self.ui.hints.differ(&before)
    }

    /// Something was done (a press, a key, the wheel): the hint that shows goes. Whether one did.
    pub fn dismiss_hints(&mut self) -> bool {
        self.ui.hints.dismiss(self.clock.now_ms())
    }

    /// The nearest node at or above `key` with a hint.
    pub(super) fn hinted_around(&self, key: &NodeKey) -> Option<NodeKey> {
        if !self.cx.reads_hints() {
            return None;
        }
        let line = self.built.node.lineage(key);
        let hinted = line.into_iter().rev().find(|node| self.cx.has_hint(&node.key));
        hinted.map(|node| node.key.clone())
    }
}
