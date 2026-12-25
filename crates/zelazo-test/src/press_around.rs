//! What a press tells the nodes around the one it lands on: those that hold it and those that do not.

use zelazo_app::EventData;
use zelazo_ir::{EventKind, Focusing, Node, NodeKey};

use crate::{HarnessError, harness::HarnessCore};

impl HarnessCore {
    /// Tells every node that listens for presses outside it and does not hold `target`.
    pub(crate) fn press_outside(&mut self, target: Option<&NodeKey>) -> Result<(), HarnessError> {
        let mut outside = Vec::new();
        let root = self.runtime.node();
        // A key of an on-screen keyboard types into the focused field: for the popup that holds the field it is
        // inside, so typing a note does not close the card the note is written in.
        let typed_into = target
            .and_then(|key| root.find(key))
            .filter(|pressed| pressed.focusing == Focusing::Kept)
            .and(self.runtime.ui().focus.as_ref());
        let owners = target.map_or_else(Vec::new, |key| owners_of(root, key));
        root.visit_indexed(|node, _| {
            let holds = |key: &NodeKey| node.find(key).is_some();
            if node.listens.contains(EventKind::PressOutside)
                && !target.is_some_and(holds)
                && !typed_into.is_some_and(holds)
                && !owners.iter().any(holds)
            {
                outside.push(node.key.clone());
            }
        });
        self.tell_those_left(outside, &EventData::PressOutside)
    }

    /// Tells every node that listens for presses inside it and holds `target`, or the owner of a layer that does.
    pub(crate) fn press_inside(&mut self, target: Option<&NodeKey>) -> Result<(), HarnessError> {
        let Some(target) = target else {
            return Ok(());
        };
        let root = self.runtime.node();
        let owners = owners_of(root, target);
        let mut inside: Vec<NodeKey> = Vec::new();
        for held in std::iter::once(target).chain(&owners) {
            for node in root.lineage(held) {
                if node.listens.contains(EventKind::PressInside) && !inside.contains(&node.key) {
                    inside.push(node.key.clone());
                }
            }
        }
        self.tell_those_left(inside, &EventData::PressInside)
    }

    /// Tells each node that the messages before did not remove.
    pub(crate) fn tell_those_left(&mut self, keys: Vec<NodeKey>, event: &EventData) -> Result<(), HarnessError> {
        for key in keys {
            if self.runtime.node().find(&key).is_some() {
                self.tell(&key, event)?;
            }
        }
        Ok(())
    }
}

/// The owner of what holds `key` (`Ties::owner`), the owner of what holds that, and so on.
fn owners_of(root: &Node, key: &NodeKey) -> Vec<NodeKey> {
    let mut owners: Vec<NodeKey> = Vec::new();
    let mut from = key;
    while let Some(owner) = root.lineage(from).into_iter().rev().find_map(Node::owner)
        && !owners.contains(owner)
    {
        owners.push(owner.clone());
        from = owner;
    }
    owners
}
