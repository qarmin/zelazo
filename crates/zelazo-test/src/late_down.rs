//! The press of a finger in a box that scrolls is told to its node only once it is known to be no swipe: when the finger
//! lifts, drags the node, or has rested on a momentary control.

use zelazo_app::EventData;
use zelazo_ir::{EventKind, NodeKey};

use crate::{error::HarnessError, harness::HarnessCore};

/// How long a finger rests on a momentary control before that hears it (Android's tap timeout, Qt's `pressDelay`).
const REST_MS: u64 = 100;

pub(crate) struct LateDown {
    pub(crate) key: NodeKey,
    pub(crate) down: EventData,
    /// When it is told to a finger that stays; `None` for a node that would not hear how the press ends, as a finger
    /// that rested may still scroll.
    rest_ms: Option<u64>,
}

impl HarnessCore {
    pub(crate) fn tell_down_later(&mut self, key: &NodeKey, down: EventData) {
        let momentary = self.handles(key, EventKind::PointerUp);
        self.late_down = Some(LateDown {
            key: key.clone(),
            down,
            rest_ms: momentary.then(|| self.runtime.clock().now_ms().saturating_add(REST_MS)),
        });
    }

    pub(crate) fn next_press_rest_ms(&self) -> Option<u64> {
        self.late_down.as_ref()?.rest_ms
    }

    /// Tells a momentary control of the finger that rests on it, once the clock is there.
    pub(crate) fn end_press_rest(&mut self) -> Result<(), HarnessError> {
        let now = self.runtime.clock().now_ms();
        let rested = |late: &LateDown| late.rest_ms.is_some_and(|due| due <= now);
        let Some(late) = self.late_down.take_if(|late| rested(late)) else {
            return Ok(());
        };
        self.keep_press_alive();
        if self.hears_down(&late.key) {
            self.down_told_at_rest = true;
            self.sync_pointer();
        }
        self.tell_late_down(&late)
    }

    /// A node that left or was disabled under the finger hears neither the press nor its end.
    pub(crate) fn tell_late_down(&mut self, late: &LateDown) -> Result<(), HarnessError> {
        if self.hears_down(&late.key) {
            return self.tell(&late.key, &late.down).map(drop);
        }
        self.runtime.forget_release();
        Ok(())
    }

    fn hears_down(&self, key: &NodeKey) -> bool {
        let enabled = self.runtime.node().find(key).is_some_and(|node| !node.state.disabled);
        enabled && self.handles(key, EventKind::PointerDown)
    }

    /// The press turned out to be none for its node, which hears nothing of its end either.
    pub(crate) fn drop_late_down(&mut self) {
        if self.late_down.take().is_some() {
            self.runtime.forget_release();
        }
    }
}
