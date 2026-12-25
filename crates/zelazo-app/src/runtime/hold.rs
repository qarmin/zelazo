//! A press that stays down: when it becomes a hold, what its node is told meanwhile, and its end.

use zelazo_ir::{EventKind, NodeKey};

use super::{App, Runtime};
use crate::event::{EventData, HOLD_MS, HOLD_REPEAT_AFTER_MS, HOLD_REPEAT_EVERY_MS, Hold};

/// A press that may become, or already is, a hold.
pub(super) struct Held {
    key: NodeKey,
    pressed_ms: u64,
    /// When the hold starts after the press: [`HOLD_MS`] or the node's own `hold_ms`.
    start_ms: u64,
    /// How many times the node was told: 0 before the hold started, 1 after `Started`, then one per repeat.
    told: u32,
    /// It hears the phases of a hold (`Element::on_hold`); without it only `Runtime::hold_started` tells of the hold.
    listens: bool,
}

impl Held {
    /// When the node is told next; never for one that heard all it wants to.
    pub(super) fn due_ms(&self) -> Option<u64> {
        if self.told > 0 && !self.listens {
            return None;
        }
        let after = match self.told {
            0 => self.start_ms,
            told => self.start_ms + (HOLD_REPEAT_AFTER_MS - HOLD_MS) + u64::from(told - 1) * HOLD_REPEAT_EVERY_MS,
        };
        Some(self.pressed_ms.saturating_add(after))
    }
}

impl<A: App> Runtime<A> {
    /// The button went down on `key`: when the node listens for holds, the clock starts counting towards one.
    pub fn press_held(&mut self, key: Option<&NodeKey>) {
        self.released_on_up = key
            .filter(|key| {
                self.built
                    .handlers
                    .contains_key(&((*key).clone(), EventKind::PointerUp))
            })
            .cloned();
        self.held = key
            .filter(|key| self.built.handlers.contains_key(&((*key).clone(), EventKind::Hold)))
            .map(|key| self.held_from_now(key, true));
    }

    /// A finger went down on the text field `key`, whose touch menu a hold opens too: the clock counts towards one also
    /// when the node does not listen for holds.
    pub fn time_hold(&mut self, key: &NodeKey) {
        if self.held.is_none() && self.built.handlers.contains_key(&(key.clone(), EventKind::TextMenu)) {
            self.held = Some(self.held_from_now(key, false));
        }
    }

    fn held_from_now(&self, key: &NodeKey, listens: bool) -> Held {
        let own = self.built.node.find(key).and_then(|node| node.hold_ms);
        Held {
            key: key.clone(),
            pressed_ms: self.clock.now_ms(),
            start_ms: own.map_or(HOLD_MS, |ms| u64::from(ms.get())),
            told: 0,
            listens,
        }
    }

    /// The pressed node left the tree and `heir`, an ancestor, holds the press now: it hears the `PointerUp` when it
    /// listens and the gone node did not take it.
    pub fn hand_over_press(&mut self, heir: &NodeKey) {
        let taken = self
            .released_on_up
            .as_ref()
            .is_some_and(|key| self.built.node.find(key).is_some());
        if !taken {
            self.released_on_up = self
                .built
                .handlers
                .contains_key(&(heir.clone(), EventKind::PointerUp))
                .then(|| heir.clone());
        }
    }

    /// The node under the press never heard of it, so it does not hear of its end.
    pub fn forget_release(&mut self) {
        self.released_on_up = None;
    }

    /// True while a press has been told to its node as a hold.
    pub fn hold_started(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.told > 0)
    }

    /// The button went up, or the press stopped being one (a pan, the pointer gone). True when a hold had started:
    /// the node is told that it ended (unless `cancelled`) and the release is not a click.
    /// A node listening for `PointerUp` hears of it either way, after the end of its hold.
    pub fn release_held(&mut self, cancelled: bool) -> bool {
        let hold = self.held.take().filter(|held| held.told > 0);
        if let Some(held) = &hold
            && !cancelled
        {
            self.fire_if_handled(&held.key, &EventData::Hold(Hold::Released));
        }
        if let Some(key) = self.released_on_up.take() {
            self.fire_if_handled(&key, &EventData::PointerUp);
        }
        hold.is_some()
    }

    /// Tells the held node of the active window what is due: that the hold started, then each repeat the clock has
    /// passed.
    pub(super) fn fire_holds(&mut self) -> usize {
        let mut fired = 0;
        let now = self.clock.now_ms();
        while let Some(held) = self
            .held
            .as_mut()
            .filter(|held| held.due_ms().is_some_and(|due| due <= now))
        {
            let hold = match held.told {
                0 => Hold::Started,
                told => Hold::Repeat(told),
            };
            held.told += 1;
            let key = held.key.clone();
            if self.built.node.find(&key).is_none_or(|node| node.state.disabled) {
                self.held = None;
                break;
            }
            self.fire_if_handled(&key, &EventData::Hold(hold));
            fired += 1;
        }
        fired
    }
}
