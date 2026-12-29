//! Pointing at a node for whoever drives the window (`window` with `pick`): the node under the pointer is outlined
//! with its key, and the press that would reach the application answers which one it is instead.

use serde_json::{Value, json};
use zelazo_app::App;
use zelazo_ir::NodeKey;
use zelazo_scene::DisplayList;

use super::Session;
use crate::overlay::{outline, picked};

#[derive(Default)]
pub(crate) struct Pick {
    active: bool,
    /// The node outlined last.
    outlined: Option<NodeKey>,
    /// What to show changed since the window last asked.
    changed: bool,
    picked: Option<Value>,
}

impl<A: App> Session<A> {
    /// Whether the next press names a node instead of reaching the application.
    pub fn picking(&self) -> bool {
        self.pick.active
    }

    /// Waits for a node to be pointed at, forgetting the last one, or stops waiting.
    pub fn set_picking(&mut self, on: bool) {
        self.pick = Pick {
            active: on,
            changed: self.pick.active != on,
            ..Pick::default()
        };
    }

    /// Whether the outline is another than the one the window shows; asked once per change.
    pub(crate) fn take_pick_change(&mut self) -> bool {
        std::mem::take(&mut self.pick.changed)
    }

    /// The node last pointed at, as `tree` tells it.
    pub(super) fn picked(&self) -> Option<&Value> {
        self.pick.picked.as_ref()
    }

    pub(super) fn follow_pick(&mut self) {
        if !self.pick.active {
            return;
        }
        let under = self.pointed_at().map(|(key, _)| key);
        self.pick.changed |= under != self.pick.outlined;
        self.pick.outlined = under;
    }

    /// Takes a press of the main button; `false` when nobody waits for one.
    pub(super) fn pick_here(&mut self, x: f32, y: f32) -> bool {
        if !self.pick.active {
            return false;
        }
        let tree = self.harness_mut().tree();
        let chain = self.harness().nodes_at(x, y);
        let picked = tree.ok().and_then(|tree| {
            let (top, _) = chain.first()?;
            let node = tree.nodes.iter().find(|node| node.key == *top)?;
            // The label of a button is on top, the button is what a click is for.
            let control = std::iter::successors(Some(node), |node| tree.nodes.get(node.parent?))
                .find(|node| node.interactive)
                .map(|node| node.key.as_str());
            let window = self.harness().runtime().active_window();
            Some(json!({"window": window.0, "x": x, "y": y, "control": control, "node": node}))
        });
        self.set_picking(false);
        self.pick.picked = picked;
        true
    }

    fn pointed_at(&self) -> Option<(NodeKey, zelazo_layout::Rect)> {
        let (x, y) = self.pointer?;
        self.harness().nodes_at(x, y).into_iter().next()
    }

    /// The outline over the window the pointer is in, in physical pixels.
    pub(super) fn pick_list(&self) -> Option<DisplayList> {
        if !self.pick.active {
            return None;
        }
        let (key, rect) = self.pointed_at()?;
        let harness = self.harness();
        let role = harness.runtime().node().find(&key).map(|node| node.role);
        let label = format!("{key}  {}", role.map_or("", zelazo_ir::Role::as_str));
        let commands = outline(
            picked(rect, label),
            self.layout_size(),
            &self.overlay_type()?,
            &harness.text_engine(),
        );
        Some(DisplayList::from_iter(commands).scaled(harness.scale_factor()))
    }
}
