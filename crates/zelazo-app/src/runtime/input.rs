//! Events delivered to nodes: dispatch, focus, and the holds and release of a press.

use zelazo_ir::{EventKind, NodeKey};

use super::{App, DispatchError, Held, Runtime};
use crate::{
    event::{EventData, HOLD_MS, Hold},
    log::Source,
};

impl<A: App> Runtime<A> {
    /// Delivers an event to a node and returns the message it produced.
    pub fn dispatch(&mut self, key: &NodeKey, data: &EventData) -> Result<A::Msg, DispatchError> {
        self.require_enabled(key)?;
        let event = data.kind();
        let handler = self
            .built
            .handlers
            .get(&(key.clone(), event))
            .ok_or_else(|| DispatchError::NoHandler {
                key: key.clone(),
                event,
            })?;
        let msg = handler.call(data).ok_or_else(|| DispatchError::Rejected {
            key: key.clone(),
            event,
        })?;
        self.apply(
            msg.clone(),
            Source::Event {
                key: key.clone(),
                event,
            },
        );
        Ok(msg)
    }

    /// Nothing has the focus any more; the node that had it is told (`Blur`) if its view cares.
    pub fn blur(&mut self) {
        self.ui.lost_focus = None;
        if let Some(previous) = self.ui.focus.take() {
            // A press beside a menu means that the keys go nowhere; a modal is still to be answered.
            self.ui.borrowed.retain(|borrowed| !borrowed.menu);
            self.ui.focus_moves += 1;
            self.fire_if_handled(&previous, &EventData::Blur);
        }
    }

    /// Moves focus to `key`, telling the old holder (`Blur`) and the new one (`Focus`) if their views care.
    pub fn focus(&mut self, key: &NodeKey) -> Result<(), DispatchError> {
        self.focus_showing(key, true)
    }

    /// Focus a click gave: the ring stays hidden until the keyboard moves focus.
    pub fn focus_by_pointer(&mut self, key: &NodeKey) -> Result<(), DispatchError> {
        self.focus_showing(key, false)
    }

    fn focus_showing(&mut self, key: &NodeKey, visible: bool) -> Result<(), DispatchError> {
        self.require_enabled(key)?;
        let ring = std::mem::replace(&mut self.ui.focus_visible, visible);
        if self.ui.focus.as_ref() == Some(key) {
            return Ok(());
        }
        let previous = self.ui.focus.replace(key.clone());
        self.ui.lost_focus = None;
        self.note_borrowed_focus(previous.as_ref(), ring, key);
        self.ui.focus_moves += 1;
        if let Some(previous) = previous {
            self.fire_if_handled(&previous, &EventData::Blur);
        }
        self.caret_to_end(key);
        self.fire_if_handled(key, &EventData::Focus);
        Ok(())
    }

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
            .map(|key| Held {
                key: key.clone(),
                pressed_ms: self.clock.now_ms(),
                start_ms: self
                    .built
                    .node
                    .find(key)
                    .and_then(|node| node.hold_ms)
                    .map_or(HOLD_MS, |ms| u64::from(ms.get())),
                told: 0,
            });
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

    fn require_enabled(&self, key: &NodeKey) -> Result<(), DispatchError> {
        let node = self
            .built
            .node
            .find(key)
            .ok_or_else(|| DispatchError::UnknownNode(key.clone()))?;
        if node.state.disabled {
            Err(DispatchError::Disabled(key.clone()))
        } else {
            Ok(())
        }
    }

    pub(super) fn fire_if_handled(&mut self, key: &NodeKey, data: &EventData) {
        let event = data.kind();
        let msg = self
            .built
            .handlers
            .get(&(key.clone(), event))
            .and_then(|handler| handler.call(data));
        if let Some(msg) = msg {
            self.apply(
                msg,
                Source::Event {
                    key: key.clone(),
                    event,
                },
            );
        }
    }
}
