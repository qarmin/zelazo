//! Scrolling nodes a view keeps at their end while what is in them grows (`ViewCx::keep_at_end`): a log, a chat.

use std::{
    collections::BTreeMap,
    sync::{PoisonError, atomic::Ordering},
};

use zelazo_ir::NodeKey;

use crate::{UiStore, ViewCx};

/// How far from the end, in pixels, still counts as there: only what rounding leaves, or a slow finger on a touchpad
/// would never get away.
const AT_END: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct End {
    request: u64,
    /// How far the node scrolled in the last layout; `None` before the first one.
    at: Option<f64>,
    /// It goes to its end with the next layout, wherever it is now.
    go: bool,
    /// What the last view heard.
    told: bool,
}

/// What a build asked for one node: the request, and what it was told.
pub(crate) type Ask = (u64, bool);

pub(crate) type Ends = BTreeMap<NodeKey, End>;

fn is_kept(end: Option<&End>, request: u64, offset: Option<f64>) -> bool {
    match end {
        None => offset.is_none(),
        Some(end) if end.request != request => true,
        Some(end) => end.go || end.at.is_some_and(|at| offset.unwrap_or(0.0) >= at - AT_END),
    }
}

/// What a layout that gave a node a new end asks of it.
struct Step {
    moves: bool,
    told_otherwise: bool,
}

/// What `UiStore::settle_ends` changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettledEnds {
    /// The nodes that went on to their new end.
    pub moved: Vec<NodeKey>,
    /// Some node came to its end or left it since the view was told.
    pub told_otherwise: bool,
}

impl SettledEnds {
    pub fn is_settled(&self) -> bool {
        self.moved.is_empty() && !self.told_otherwise
    }
}

impl UiStore {
    pub(crate) fn ends_asked(&mut self, asked: BTreeMap<NodeKey, Ask>) {
        let mut last = std::mem::take(&mut self.ends);
        self.ends = asked
            .into_iter()
            .map(|(key, (request, told))| {
                let end = match last.remove(&key) {
                    Some(end) if end.request == request => End { told, ..end },
                    before => End {
                        request,
                        at: before.and_then(|end| end.at),
                        go: told,
                        told,
                    },
                };
                (key, end)
            })
            .collect();
    }

    /// The nodes a view keeps at their end.
    pub fn kept_at_end(&self) -> impl Iterator<Item = &NodeKey> {
        self.ends.keys()
    }

    /// Whether a node a view keeps at its end was there in the last layout.
    pub(crate) fn is_at_end(&self, key: &NodeKey) -> bool {
        let offset = self.scroll.get(key).map(|offset| offset.y);
        self.ends
            .get(key)
            .is_some_and(|end| is_kept(Some(end), end.request, offset))
    }

    fn end_step(&self, key: &NodeKey, range: f64) -> Option<Step> {
        let end = self.ends.get(key)?;
        let offset = self.scroll.get(key).map_or(0.0, |offset| offset.y);
        let kept = end.go || offset >= end.at.unwrap_or(range) - AT_END;
        let there = kept || offset >= range - AT_END;
        Some(Step {
            moves: kept && offset < range - AT_END,
            told_otherwise: there != end.told,
        })
    }

    /// What `settle_ends` would change.
    pub fn unsettled_ends(&self, ranges: &[(NodeKey, f64)]) -> SettledEnds {
        let mut settled = SettledEnds::default();
        for (key, range) in ranges {
            let Some(step) = self.end_step(key, *range) else {
                continue;
            };
            if step.moves {
                settled.moved.push(key.clone());
            }
            settled.told_otherwise |= step.told_otherwise;
        }
        settled
    }

    /// Takes how far the kept nodes scroll after a layout: one that was at its end goes on to the new one, one the
    /// user scrolled away stays where it is.
    pub fn settle_ends(&mut self, ranges: &[(NodeKey, f64)]) {
        for (key, range) in ranges {
            if self.end_step(key, *range).is_some_and(|step| step.moves) {
                let mut to = self.scroll.get(key).copied().unwrap_or_default();
                to.y = *range;
                self.settle_scroll(key, to);
            }
            if let Some(end) = self.ends.get_mut(key) {
                end.at = Some(*range);
                end.go = false;
            }
        }
    }
}

impl ViewCx {
    /// Keeps the scrolling node with this key at its end while its content grows, as a log or a chat does, and says
    /// whether it is there: from the first frame, until the user scrolls away, and again once the user is back at the
    /// end. A view that shows a "to the newest" button while this says `false` is built again when it changes. Ask in
    /// every build; a build that does not ask leaves the node where it is.
    ///
    /// ```
    /// # use zelazo_app::{App, Element, Task, ViewCx};
    /// # use zelazo_ir::{LayoutStyle, Overflow};
    /// # struct Chat { said: Vec<String> }
    /// # impl App for Chat {
    /// # type Msg = ();
    /// # fn update(&mut self, _: ()) -> Task<()> { Task::none() }
    /// fn view(&self, cx: &ViewCx) -> Element<()> {
    ///     cx.keep_at_end("chat");
    ///     Element::container("chat")
    ///         .layout(LayoutStyle { overflow_y: Overflow::Scroll, ..LayoutStyle::default() })
    ///         .with_children(self.said.iter().enumerate().map(|(i, text)| Element::text(format!("said-{i}"), text.as_str())))
    /// }
    /// # }
    /// ```
    pub fn keep_at_end(&self, key: &str) -> bool {
        self.keep_at_end_on_request(key, 0)
    }

    /// [`ViewCx::keep_at_end`] that also brings the node back to its end whenever `request` is another number: the
    /// button that says "to the newest", a message of one's own that was just sent.
    pub fn keep_at_end_on_request(&self, key: &str, request: u64) -> bool {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        let offset = self.scroll.get(&key).map(|offset| offset.y);
        let kept = is_kept(self.ends.get(&key), request, offset);
        let mut asked = self.ends_asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.insert(key, (request, kept));
        kept
    }

    pub(crate) fn take_ends_asked(&self) -> BTreeMap<NodeKey, Ask> {
        std::mem::take(&mut *self.ends_asked.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
