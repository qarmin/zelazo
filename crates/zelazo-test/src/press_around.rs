//! What a press tells the nodes around the one it lands on: those that hold it and those that do not.

use zelazo_app::EventData;
use zelazo_ir::{EventKind, Focusing, Node, NodeKey};
use zelazo_layout::Point;

use crate::{HarnessError, harness::HarnessCore};

impl HarnessCore {
    /// The topmost node a press at `point` lands on: `target`, which hears it, or what lies in that; without a target the
    /// blank part of a popup or of the page.
    pub(crate) fn landed(&self, target: Option<&NodeKey>, point: Option<Point>) -> Option<NodeKey> {
        let top = || self.hit_layout()?.hit_test(point?).map(|top| top.key.clone());
        match (target, top()) {
            (Some(target), Some(top)) if self.runtime.node().find(target)?.find(&top).is_some() => Some(top),
            (Some(target), _) => Some(target.clone()),
            (None, top) => top,
        }
    }

    /// Tells every node that listens for presses outside it and does not hold `landed`, where a press that `target` hears
    /// landed.
    pub(crate) fn press_outside(
        &mut self,
        target: Option<&NodeKey>,
        landed: Option<&NodeKey>,
    ) -> Result<(), HarnessError> {
        let mut outside = Vec::new();
        let root = self.runtime.node();
        // A key of an on-screen keyboard types into the focused field: for the popup that holds the field it is
        // inside, so typing a note does not close the card the note is written in.
        let typed_into = target
            .and_then(|key| root.find(key))
            .filter(|pressed| pressed.focusing == Focusing::Kept)
            .and(self.runtime.ui().focus.as_ref());
        let owners = landed.map_or_else(Vec::new, |key| owners_of(root, key));
        root.visit_indexed(|node, _| {
            let holds = |key: &NodeKey| node.find(key).is_some();
            if node.listens.contains(EventKind::PressOutside)
                && !landed.is_some_and(holds)
                && !typed_into.is_some_and(holds)
                && !owners.iter().any(holds)
            {
                outside.push(node.key.clone());
            }
        });
        self.tell_those_left(outside, &EventData::PressOutside)
    }

    /// Tells every node that listens for presses inside it and holds `landed`, or the owner of a layer that does.
    pub(crate) fn press_inside(&mut self, landed: Option<&NodeKey>) -> Result<(), HarnessError> {
        let Some(landed) = landed else {
            return Ok(());
        };
        let root = self.runtime.node();
        let owners = owners_of(root, landed);
        let mut inside: Vec<NodeKey> = Vec::new();
        for held in std::iter::once(landed).chain(&owners) {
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
