use zelazo_app::{Key, Modifiers};
use zelazo_ir::NodeKey;

use crate::{explore::rules::top_modal, harness::HarnessCore, tree::TreeDump};

/// How many presses a Tab tour of `tree` takes: one more than the shown, enabled Tab stops of the top modal or the
/// window, none when there are fewer than two (a lone stop keeps the focus by right).
pub(crate) fn tour_length(tree: &TreeDump) -> usize {
    let scope = top_modal(tree).map(|modal| modal.idx.as_slice());
    let stops = tree
        .nodes
        .iter()
        .filter(|node| {
            node.focusable
                && node.visible
                && !node.state.disabled
                && scope.is_none_or(|scope| node.idx.starts_with(scope))
        })
        .count();
    if stops < 2 { 0 } else { stops + 1 }
}

impl HarnessCore {
    /// Presses Tab `presses` times; returns the node a keyboard cannot leave: one that keeps the focus through Tab,
    /// Shift+Tab, and Escape followed by Tab (WCAG 2.1.2). A code editor that indents with Tab and lets Shift+Tab out
    /// is no trap; the tour ends there.
    pub(crate) fn tab_tour(&mut self, presses: usize) -> Option<NodeKey> {
        let trap = self.tour(presses);
        // No hand presses Tab so often within one frame.
        self.forget_spent();
        trap
    }

    fn tour(&mut self, presses: usize) -> Option<NodeKey> {
        for _ in 0..presses {
            let before = self.runtime.ui().focus.clone();
            if !self.keeps_focus_through(&[(Key::Tab, Modifiers::NONE)]) {
                continue;
            }
            let ways_out: [&[(Key, Modifiers)]; 2] = [
                &[(Key::Tab, Modifiers::SHIFT)],
                &[(Key::Escape, Modifiers::NONE), (Key::Tab, Modifiers::NONE)],
            ];
            if ways_out.iter().all(|keys| self.keeps_focus_through(keys)) {
                return before;
            }
            return None;
        }
        None
    }

    /// Presses `keys` in order and tells whether the focus is where it was before them.
    fn keeps_focus_through(&mut self, keys: &[(Key, Modifiers)]) -> bool {
        let before = self.runtime.ui().focus.clone();
        for &(key, modifiers) in keys {
            if self.press_key(key, modifiers).is_err() {
                return false;
            }
        }
        before.is_some() && self.runtime.ui().focus == before
    }
}
