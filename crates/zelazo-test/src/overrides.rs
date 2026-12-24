use crate::{HarnessError, cause::Reason, harness::HarnessCore, selector::Selector};

impl HarnessCore {
    /// Changes a node from outside the application with a JSON merge patch of its own fields, such as
    /// `{"layout": {"gap": 12}}`; the change stays over every rebuild of the view until `reset_nodes`.
    pub fn set_node(&mut self, selector: impl Into<Selector>, patch: serde_json::Value) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        self.runtime.override_node(&key, patch)?;
        self.dirty.add(Reason::Settings);
        Ok(())
    }

    /// Takes back what `set_node` changed on one node, or on every node; returns whether anything was changed.
    pub fn reset_nodes(&mut self, selector: Option<Selector>) -> Result<bool, HarnessError> {
        let key = selector.map(|selector| self.resolve(selector)).transpose()?;
        let had = self.runtime.reset_overrides(key.as_ref());
        self.dirty.add_if(had, Reason::Settings);
        Ok(had)
    }

    /// A node as the view built it and `set_node` changed it, without its children: what a patch is merged into.
    pub fn node_json(&mut self, selector: impl Into<Selector>) -> Result<serde_json::Value, HarnessError> {
        let key = self.resolve(selector)?;
        let Some(mut node) = self.runtime.node().find(&key).cloned() else {
            return Err(HarnessError::NoSuchNode(key.to_string()));
        };
        node.children.clear();
        Ok(serde_json::to_value(&node)?)
    }
}
