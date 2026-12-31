//! Questions a test asks: which key a selector names, a node's state, place and text, the frame's diagnostics.

use zelazo_ir::{Diagnostic, DiagnosticGroup, Diagnostics, NodeKey};
use zelazo_layout::{Point, Rect};

use crate::{cause::Reason, error::HarnessError, harness::HarnessCore, selector::Selector};

impl HarnessCore {
    /// The key a selector names; a point resolves to the interactive node under it.
    pub fn resolve(&mut self, selector: impl Into<Selector>) -> Result<NodeKey, HarnessError> {
        let selector = selector.into();
        self.ensure_shown()?;
        // A view that shows something for the focused node (an on-screen keyboard) is asked about as it is now.
        let built = self.runtime.sync_view();
        self.dirty.add_if(built, Reason::View);
        if let Some(key) = self.look_up(&selector)? {
            return Ok(key);
        }
        // A view that follows its laid out size builds some nodes only in the next frame.
        self.ensure_frame()?;
        if let Selector::Find(find) = &selector {
            return crate::find::find_one(self.runtime.node(), find);
        }
        self.look_up(&selector)?
            .ok_or_else(|| HarnessError::NoSuchNode(selector.to_string()))
    }

    fn look_up(&mut self, selector: &Selector) -> Result<Option<NodeKey>, HarnessError> {
        Ok(match selector {
            Selector::Key(key) => self.runtime.node().find(key).map(|node| node.key.clone()),
            Selector::Idx(path) => self.runtime.node().at_idx(path).map(|node| node.key.clone()),
            Selector::Point(x, y) => self.interactive_at(*x, *y)?,
            Selector::At(key, x, y) => {
                let (x, y) = self.point_in(key, *x, *y)?;
                self.interactive_at(x, y)?
            }
            Selector::Find(find) => crate::find::find_one(self.runtime.node(), find).ok(),
        })
    }

    /// The window point `(x, y)` of a node's own coordinates, where the node is drawn.
    pub(crate) fn point_in(&mut self, key: &NodeKey, x: f32, y: f32) -> Result<(f32, f32), HarnessError> {
        let rect = self.rect(key)?;
        let point = Point {
            x: rect.x + x,
            y: rect.y + y,
        };
        let layout = self.layout()?;
        let point = layout
            .get(key)
            .and_then(|placed| layout.drawn(placed.index))
            .map_or(point, |drawn| drawn.point(point));
        Ok((point.x, point.y))
    }

    /// The nearest node at or above the point that listens for events: a label inside a button counts as the button.
    pub(crate) fn interactive_at(&mut self, x: f32, y: f32) -> Result<Option<NodeKey>, HarnessError> {
        self.ensure_frame()?;
        let Some(layout) = self.hit_layout() else {
            return Ok(None);
        };
        let root = self.runtime.node();
        let chain = layout.hit_chain(Point { x, y });
        Ok(chain
            .iter()
            .filter_map(|placed| root.at_idx(placed.path.idx()))
            .find(|node| node.hears_pointer())
            .map(|node| node.key.clone()))
    }

    /// The state of a node (disabled, checked, selected, expanded, its value), as the view built it: what a test
    /// asserts on without walking the tree itself.
    pub fn state(&mut self, selector: impl Into<Selector>) -> Result<zelazo_ir::State, HarnessError> {
        let key = self.resolve(selector)?;
        self.runtime
            .node()
            .find(&key)
            .map(|node| node.state.clone())
            .ok_or_else(|| HarnessError::NoSuchNode(key.to_string()))
    }

    /// Whether a node can be used: it is there and not disabled.
    pub fn is_enabled(&mut self, selector: impl Into<Selector>) -> Result<bool, HarnessError> {
        Ok(!self.state(selector)?.disabled)
    }

    pub fn rect(&mut self, selector: impl Into<Selector>) -> Result<Rect, HarnessError> {
        let key = self.resolve(selector)?;
        self.layout()?
            .get(&key)
            .map(|placed| placed.rect)
            .ok_or_else(|| HarnessError::NoSuchNode(format!("a layout for {key}")))
    }

    /// What a node says: the literal text of a text node, the value of a field, otherwise the first text under
    /// the node (the label of a button).
    pub fn text(&self, key: &str) -> Option<String> {
        fn literal(node: &zelazo_ir::Node) -> Option<&String> {
            match &node.kind {
                zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(text)) => Some(text),
                _ => None,
            }
        }
        fn first_literal(node: &zelazo_ir::Node) -> Option<&String> {
            node.children
                .iter()
                .find_map(|child| literal(child).or_else(|| first_literal(child)))
        }
        let node = self.runtime.node().find(&NodeKey::new(key))?;
        if let Some(text) = literal(node) {
            return Some(text.clone());
        }
        match &node.state.value {
            Some(zelazo_ir::Value::Text(value)) => Some(value.clone()),
            _ => first_literal(node).cloned(),
        }
    }

    /// Every diagnostic of the current frame and of tasks that have run since: view, IR, layout, scene, render.
    pub fn diagnostics(&mut self) -> Result<Diagnostics, HarnessError> {
        self.ensure_frame()?;
        let mut all = self
            .rendered
            .as_ref()
            .map_or_default(|rendered| rendered.diagnostics.clone());
        all.extend(self.runtime.task_diagnostics().clone());
        Ok(all)
    }

    /// The diagnostics of the last frame drawn and of the tasks, without drawing a new one.
    pub fn known_diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        let frame = self.rendered.iter().flat_map(|rendered| rendered.diagnostics.iter());
        frame.chain(self.runtime.task_diagnostics().iter())
    }

    /// The diagnostics this test's policy treats as failures.
    pub fn failures(&mut self) -> Result<Vec<Diagnostic>, HarnessError> {
        let all = self.diagnostics()?;
        Ok(all
            .failing(self.policy.minimum, &self.policy.allowed)
            .into_iter()
            .cloned()
            .collect())
    }

    /// Panics with every failing diagnostic, its node and its fix, when the current frame has any the policy rejects.
    pub fn assert_clean(&mut self) {
        match self.failures() {
            Ok(found) if found.is_empty() => {}
            Ok(found) => {
                let groups = DiagnosticGroup::of(&found);
                let lines: Vec<String> = groups.iter().map(|group| format!("  {group}")).collect();
                panic!("{} diagnostics fail this test:\n{}", found.len(), lines.join("\n"));
            }
            Err(error) => panic!("the frame could not be produced: {error}"),
        }
    }
}
