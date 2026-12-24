//! Events delivered to nodes: dispatch, focus, and the holds and release of a press.

use zelazo_ir::NodeKey;

use super::{App, DispatchError, Runtime};
use crate::{event::EventData, log::Source};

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
        self.ui.hints.focused(None);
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
        let hinted = visible.then(|| self.hinted_around(key)).flatten();
        self.ui.hints.focused(hinted);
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
