//! The pointer and the focus over nodes with a hint (`ViewCx::shows_hint`).

use zelazo_ir::{Node, NodeKey};

use super::{App, Runtime};
use crate::{HintPoint, UiStore, ViewCx};

impl<A: App> Runtime<A> {
    /// Whether the last build asked whether the hint of any node shows.
    pub fn view_reads_hints(&self) -> bool {
        self.cx.reads_hints()
    }

    /// The pointer moved and is now over the node with a hint `over` ([`Self::hint_in`]), `at` it; `busy` while it holds something
    /// down. Returns whether that changes what the view shows.
    pub fn point_at_hint(&mut self, over: Option<NodeKey>, at: Option<HintPoint>, busy: bool) -> bool {
        self.ui.hints.pointed(over, at, busy, self.clock.now_ms())
    }

    /// Something was done (a press, a key, the wheel): the hint that shows goes. Whether one did.
    pub fn dismiss_hints(&mut self) -> bool {
        self.ui.hints.dismiss(self.clock.now_ms())
    }

    /// The innermost node with a hint of `line`, the nodes from the root down to one.
    pub fn hint_in(&self, line: &[&Node]) -> Option<NodeKey> {
        self.cx.hint_in(line)
    }

    /// Whether the text at the end of `line` gets a hint with the whole of it when it is shortened
    /// ([`ViewCx::rested_text`]).
    pub fn tells_whole_text(&self, line: &[&Node]) -> bool {
        self.cx.tells_whole_text(line)
    }

    pub(super) fn hinted_around(&self, key: &NodeKey) -> Option<NodeKey> {
        if !self.cx.reads_hints() {
            return None;
        }
        self.hint_in(&self.built.node.lineage(key))
    }

    /// When the active window is to be built again although nothing happens.
    pub(super) fn wakes_ms(&self) -> Option<u64> {
        wakes_ms(self.wake_at, &self.cx, &self.ui)
    }
}

/// When a view asked to be built again, or the hint the pointer rests on in it is due.
pub(super) fn wakes_ms(asked: Option<u64>, cx: &ViewCx, ui: &UiStore) -> Option<u64> {
    asked.into_iter().chain(cx.hint_due(ui)).min()
}
