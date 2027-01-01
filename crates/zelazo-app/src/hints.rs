//! When a node shows its hint: the pointer rests on it, or the keyboard brought the focus to it, and nothing was done
//! since.

use std::collections::BTreeSet;

use zelazo_ir::{Node, NodeKey, Primitive, TextOverflow};

/// How long the pointer rests on a node before its hint shows: a pointer passing over shows nothing.
pub const TOOLTIP_DELAY_MS: u64 = 500;
/// How long it rests while hints are being read: one showed a moment ago.
pub const NEXT_TOOLTIP_DELAY_MS: u64 = 60;
/// How long after a hint went the next one still comes sooner.
const READING_MS: u64 = 500;
/// How far a hand that trembles moves a pointer that rests, in units of layout.
const REST_SLOP: f32 = 2.0;

/// Where the pointer rests on a node with a hint, from its top left corner, and how large the node is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HintPoint {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl HintPoint {
    fn is_beside(&self, other: &Self) -> bool {
        (self.x - other.x).hypot(self.y - other.y) <= REST_SLOP
    }
}

/// What a view asked about hints.
#[derive(Debug, Default)]
pub(crate) struct HintsAsked {
    /// The nodes with a hint of their own.
    pub(crate) nodes: BTreeSet<NodeKey>,
    /// Those that tell the whole of any shortened text in them.
    pub(crate) around_texts: BTreeSet<NodeKey>,
}

impl HintsAsked {
    pub(crate) fn any(&self) -> bool {
        !self.nodes.is_empty() || !self.around_texts.is_empty()
    }

    /// The node whose hint belongs to the innermost of `line`.
    pub(crate) fn hint_in(&self, line: &[&Node]) -> Option<NodeKey> {
        let own = line.iter().rposition(|node| self.nodes.contains(&node.key));
        let inside = line.get(own.map_or(0, |own| own + 1)..)?;
        let key = self.text_in(inside).or_else(|| Some(&line.get(own?)?.key));
        key.cloned()
    }

    /// The text at the end of `line` when something in `line` tells the whole of it.
    pub(crate) fn text_in<'a>(&self, line: &[&'a Node]) -> Option<&'a NodeKey> {
        let text = line.last().filter(|node| ends_in_ellipsis(node))?;
        let told = line.iter().any(|node| self.around_texts.contains(&node.key));
        told.then_some(&text.key)
    }
}

fn ends_in_ellipsis(node: &Node) -> bool {
    let overflow = node.style.effects.text.as_ref().map(|text| text.overflow);
    matches!(node.kind, Primitive::Text(_))
        && matches!(overflow, Some(TextOverflow::Ellipsis | TextOverflow::EllipsisMiddle))
}

/// Where hints are due, on the application's clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hints {
    /// The node with a hint the pointer is over.
    over: Option<NodeKey>,
    /// Where on it the pointer was before the hint showed; `None` when it was named by its key alone.
    at: Option<HintPoint>,
    /// When the pointer came to rest there.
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
            let rests = self.at.zip(at).is_some_and(|(before, now)| before.is_beside(&now));
            if !shows && !rests {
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
