//! Places a view asked to scroll to (`Element::scroll_to`): each request is applied once, and again for another size of
//! its node only while the node is where the request put it.

use std::collections::BTreeMap;

use rustc_hash::FxHashSet;
use zelazo_ir::NodeKey;

use crate::{
    element::ScrollRequest,
    far_start::StartAxis,
    ui::{ScrollOffset, UiStore},
};

/// The last request applied to a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AppliedScroll {
    pub(crate) request: u64,
    /// Where the node was scrolled to before.
    from: ScrollOffset,
    /// Where the request left it; anywhere else it was scrolled since.
    at: ScrollOffset,
}

impl UiStore {
    /// The number of the request applied to a node last.
    pub fn scroll_request(&self, key: &NodeKey) -> Option<u64> {
        self.scroll_requests.get(key).map(|last| last.request)
    }

    /// Moves the offsets a view's new scroll requests ask for; the first node that moved.
    pub(crate) fn apply_scroll_requests(&mut self, requests: &BTreeMap<NodeKey, ScrollRequest>) -> Option<NodeKey> {
        let mut moved = None;
        for (key, wanted) in requests {
            if self.scroll_request(key) == Some(wanted.request) {
                continue;
            }
            let offset = self.scroll.entry(key.clone()).or_default();
            let from = *offset;
            offset.y = wanted.y;
            if let Some(x) = wanted.x {
                offset.x = x;
                self.far_starts.sent_to(key, StartAxis::Across);
            }
            let at = *offset;
            if at != from {
                moved.get_or_insert_with(|| key.clone());
            }
            self.far_starts.sent_to(key, StartAxis::Down);
            let request = wanted.request;
            self.scroll_requests
                .insert(key.clone(), AppliedScroll { request, from, at });
        }
        moved
    }

    /// Has the request of a node computed again, which got another size than the view knew. One applied before the
    /// size was known at all (`first`) was a guess, so it is computed from where the node was; one the user scrolled
    /// away from is over.
    pub(crate) fn repeat_scroll_request(&mut self, key: &NodeKey, first: bool) {
        let Some(applied) = self.scroll_requests.get(key).copied() else {
            return;
        };
        let in_place = self.scroll.get(key).copied().unwrap_or_default() == applied.at;
        if first && in_place {
            self.scroll.insert(key.clone(), applied.from);
        }
        if first || in_place {
            self.scroll_requests.remove(key);
        }
    }

    /// A node that comes back starts anew and goes where its view asks, unless it has a place of its own to come back to
    /// (`ViewCx::scroll_place`): what was asked for before it went is over then.
    pub(crate) fn forget_requests_of_gone(&mut self, alive: &FxHashSet<NodeKey>) {
        if self.scroll_requests.keys().all(|key| alive.contains(key)) {
            return;
        }
        let returning: FxHashSet<NodeKey> = self.nodes_with_places().cloned().collect();
        self.scroll_requests
            .retain(|key, _| alive.contains(key) || returning.contains(key));
    }

    /// Moves an offset for the content's sake (it became shorter, rows came in above those in view), which is not
    /// scrolling it away from where a request put it.
    pub fn settle_scroll(&mut self, key: &NodeKey, to: ScrollOffset) {
        let before = self.scroll.insert(key.clone(), to).unwrap_or_default();
        if let Some(applied) = self.scroll_requests.get_mut(key).filter(|applied| applied.at == before) {
            applied.at = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(request: u64, y: f64) -> BTreeMap<NodeKey, ScrollRequest> {
        BTreeMap::from([(NodeKey::new("list"), ScrollRequest { request, x: None, y })])
    }

    #[test]
    fn a_request_is_computed_again_for_a_new_size_until_the_user_scrolls() {
        let mut ui = UiStore::default();
        let key = NodeKey::new("list");
        ui.scroll_by(&key, 0.0, 30.0);
        assert_eq!(ui.apply_scroll_requests(&request(1, 500.0)), Some(key.clone()));
        assert_eq!(ui.apply_scroll_requests(&request(1, 700.0)), None, "applied already");
        ui.repeat_scroll_request(&key, true);
        assert_eq!(
            ui.scroll.get(&key).map(|offset| offset.y),
            Some(30.0),
            "that was a guess"
        );
        ui.apply_scroll_requests(&request(1, 700.0));
        ui.settle_scroll(&key, ScrollOffset { x: 0.0, y: 600.0 });
        ui.repeat_scroll_request(&key, false);
        ui.apply_scroll_requests(&request(1, 550.0));
        assert_eq!(ui.scroll.get(&key).map(|offset| offset.y), Some(550.0));
        ui.scroll_by(&key, 0.0, 10.0);
        ui.repeat_scroll_request(&key, false);
        assert_eq!(ui.apply_scroll_requests(&request(1, 700.0)), None);
        assert!(ui.apply_scroll_requests(&request(2, 700.0)).is_some());
    }
}
