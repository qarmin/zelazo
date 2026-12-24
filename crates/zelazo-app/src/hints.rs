//! When a node shows its hint: the pointer rests on it, or the keyboard brought the focus to it, and nothing was done
//! since.

use zelazo_ir::NodeKey;

/// How long the pointer rests on a node before its hint shows: a pointer passing over shows nothing.
pub const TOOLTIP_DELAY_MS: u64 = 500;
/// How long it rests while hints are being read: one showed a moment ago.
pub const NEXT_TOOLTIP_DELAY_MS: u64 = 60;
/// How long after a hint went the next one still comes sooner.
const READING_MS: u64 = 500;

/// Where the pointer rests on a node with a hint, from its top left corner, and how large the node is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HintPoint {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Where hints are due, on the application's clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hints {
    /// The node with a hint the pointer is over.
    over: Option<NodeKey>,
    /// Where on it the pointer was before the hint showed; `None` when it was named by its key alone.
    at: Option<HintPoint>,
    /// When the pointer last moved before the hint showed.
    since_ms: u64,
    delay_ms: u64,
    /// Something was done while the pointer was there: it has to come anew.
    dismissed: bool,
    /// When a hint last went because the pointer left it.
    gone_ms: Option<u64>,
    /// The node with a hint the keyboard brought the focus to.
    focus: Option<NodeKey>,
}

impl Hints {
    fn due_ms(&self) -> Option<u64> {
        (self.over.is_some() && !self.dismissed).then(|| self.since_ms.saturating_add(self.delay_ms))
    }

    /// The nodes whose hints show, because of the pointer and because of the focus. A view is built again only when these
    /// change: one that is still to come changes nothing yet.
    pub(crate) fn shown(&self, now_ms: u64) -> [Option<&NodeKey>; 2] {
        let rested = self.due_ms().is_some_and(|due| now_ms >= due);
        [self.over.as_ref().filter(|_| rested), self.focus.as_ref()]
    }

    /// Where the pointer rests on `node` whose hint shows for it.
    pub(crate) fn point_on(&self, node: &NodeKey, now_ms: u64) -> Option<HintPoint> {
        self.at.filter(|_| self.shown(now_ms)[0] == Some(node))
    }

    /// When the hint under the pointer shows, unless it does already.
    pub(crate) fn next_ms(&self, now_ms: u64) -> Option<u64> {
        self.due_ms().filter(|due| *due > now_ms)
    }

    /// The pointer moved over `over`, `at` it, or came to it; `busy` while it holds something down. Whether the hint it showed goes.
    pub(crate) fn pointed(&mut self, over: Option<NodeKey>, at: Option<HintPoint>, busy: bool, now_ms: u64) -> bool {
        let shows = self.shown(now_ms)[0].is_some();
        if over == self.over {
            if !shows {
                self.since_ms = now_ms;
                self.at = at;
            }
            self.dismissed |= busy;
            return shows && busy;
        }
        if shows {
            self.gone_ms = Some(now_ms);
        }
        let reading = self
            .gone_ms
            .is_some_and(|gone| now_ms.saturating_sub(gone) <= READING_MS);
        self.delay_ms = if reading {
            NEXT_TOOLTIP_DELAY_MS
        } else {
            TOOLTIP_DELAY_MS
        };
        self.over = over;
        self.at = at;
        self.since_ms = now_ms;
        self.dismissed = busy;
        shows
    }

    pub(crate) fn focused(&mut self, node: Option<NodeKey>) {
        self.focus = node;
    }

    /// A press, a key or the wheel: what shows goes and nothing is being read any more.
    /// Whether one showed.
    pub(crate) fn dismiss(&mut self, now_ms: u64) -> bool {
        let showed = self.shown(now_ms) != [None, None];
        self.dismissed = true;
        self.gone_ms = None;
        self.focus = None;
        showed
    }

    /// The nodes the pointer and the focus were on, without a hint in the last build, have none to show.
    pub(crate) fn retain(&mut self, asked: impl Fn(&NodeKey) -> bool) {
        if self.over.as_ref().is_some_and(|over| !asked(over)) {
            self.over = None;
        }
        self.focus = self.focus.take().filter(asked);
    }
}
