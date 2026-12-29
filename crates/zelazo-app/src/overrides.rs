use std::collections::BTreeMap;

use serde_json::Value;
use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics, Node, NodeKey, pseudo_tree};

/// The fields of a node that can be changed from outside. The key, the role, the events and the children belong
/// to the view: changing them would break the handlers the view attached.
pub const OVERRIDABLE_FIELDS: [&str; 8] = [
    "name",
    "description",
    "state",
    "layer",
    "layout",
    "style",
    "cursor",
    "kind",
];

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum OverrideError {
    #[error("the view has no node with key {0}")]
    UnknownNode(NodeKey),
    #[error("a node patch is a JSON object of node fields")]
    NotAnObject,
    #[error("the node field {0:?} cannot be changed; these can: {OVERRIDABLE_FIELDS:?}")]
    Field(String),
    #[error("the patch does not fit node {key}: {reason}")]
    Invalid { key: NodeKey, reason: String },
}

/// JSON merge patch (RFC 7386): objects merge field by field, `null` removes a field, anything else replaces.
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(changes) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(serde_json::Map::new());
    }
    let Value::Object(fields) = target else {
        return;
    };
    for (name, change) in changes {
        if change.is_null() {
            fields.remove(name);
        } else {
            merge(fields.entry(name.clone()).or_insert(Value::Null), change);
        }
    }
}

/// The node with the patch merged into its own fields; its children are not looked at.
fn patched(node: &mut Node, patch: &Value) -> Result<(), String> {
    let children = std::mem::take(&mut node.children);
    let merged = serde_json::to_value(&*node).and_then(|mut json| {
        merge(&mut json, patch);
        serde_json::from_value::<Node>(json)
    });
    let outcome = match merged {
        Ok(changed) => {
            *node = changed;
            Ok(())
        }
        Err(error) => Err(error.to_string()),
    };
    node.children = children;
    outcome
}

/// Changes to nodes made from outside the application (the `set` of the control protocol), kept by node key and
/// applied again to every view the application builds, until they are taken back. A development aid for trying a
/// padding, a color or a text on the running application; the view stays the only source of the tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overrides {
    patches: BTreeMap<NodeKey, Vec<Value>>,
    pub(crate) longer_texts: bool,
}

impl Overrides {
    pub fn is_empty(&self) -> bool {
        self.patches.is_empty()
    }

    /// The patches of every changed node, in the order they were set.
    pub fn iter(&self) -> impl Iterator<Item = (&NodeKey, &[Value])> {
        self.patches.iter().map(|(key, patches)| (key, patches.as_slice()))
    }

    /// Checks the patch against the node as it is now and keeps it.
    pub(crate) fn add(&mut self, root: &Node, key: &NodeKey, patch: Value) -> Result<(), OverrideError> {
        let Value::Object(fields) = &patch else {
            return Err(OverrideError::NotAnObject);
        };
        if let Some(name) = fields.keys().find(|name| !OVERRIDABLE_FIELDS.contains(&name.as_str())) {
            return Err(OverrideError::Field(name.clone()));
        }
        let mut node = root
            .find(key)
            .cloned()
            .ok_or_else(|| OverrideError::UnknownNode(key.clone()))?;
        patched(&mut node, &patch).map_err(|reason| OverrideError::Invalid {
            key: key.clone(),
            reason,
        })?;
        self.patches.entry(key.clone()).or_default().push(patch);
        Ok(())
    }

    /// Forgets the changes of one node; returns whether it had any.
    pub(crate) fn remove(&mut self, key: &NodeKey) -> bool {
        self.patches.remove(key).is_some()
    }

    pub(crate) fn clear(&mut self) {
        self.patches.clear();
    }

    /// Applies every patch to a freshly built view. A node the view no longer has keeps its patches for when it
    /// comes back; a patch that no longer fits its node is reported and left out.
    pub(crate) fn apply(&self, root: &mut Node, diagnostics: &mut Diagnostics) {
        if self.longer_texts {
            pseudo_tree(root);
        }
        for (key, patches) in &self.patches {
            let Some(node) = root.find_mut(key) else {
                continue;
            };
            for patch in patches {
                if let Err(reason) = patched(node, patch) {
                    let message = format!("the change set on node {:?} no longer fits it: {reason}", key.as_str());
                    diagnostics.push(
                        Diagnostic::new(Code::OverrideRejected, message)
                            .hint("take the change back with `set` and `reset`, or set one that fits the node")
                            .with("node_key", DataValue::Text(key.to_string())),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use zelazo_ir::{Cursor, Role};

    use super::*;

    fn tree() -> Node {
        Node::container("root")
            .with_children([Node::new("save", Role::Button).with_children([Node::text("label", "Save")])])
    }

    #[test]
    fn a_merge_patch_changes_named_fields_and_null_takes_one_back() {
        let mut value = json!({"a": {"b": 1, "c": 2}, "d": 3});
        merge(&mut value, &json!({"a": {"b": null, "e": [1]}, "d": {"f": 4}}));
        assert_eq!(value, json!({"a": {"c": 2, "e": [1]}, "d": {"f": 4}}));
    }

    #[test]
    fn patches_are_checked_when_set_and_applied_to_every_build() {
        let mut overrides = Overrides::default();
        let root = tree();
        let save = NodeKey::new("save");
        overrides.add(&root, &save, json!({"cursor": "pointer"})).unwrap();
        overrides
            .add(
                &root,
                &NodeKey::new("label"),
                json!({"kind": {"text": {"literal": "Store"}}}),
            )
            .unwrap();
        assert_eq!(
            overrides.add(&root, &save, json!({"children": []})),
            Err(OverrideError::Field("children".to_owned()))
        );
        assert_eq!(overrides.add(&root, &save, json!(3)), Err(OverrideError::NotAnObject));
        assert!(matches!(
            overrides.add(&root, &save, json!({"layout": {"no_such": 1}})),
            Err(OverrideError::Invalid { .. })
        ));
        assert_eq!(
            overrides.add(&root, &NodeKey::new("gone"), json!({})),
            Err(OverrideError::UnknownNode(NodeKey::new("gone")))
        );

        let (mut built, mut diagnostics) = (tree(), Diagnostics::default());
        overrides.apply(&mut built, &mut diagnostics);
        assert!(diagnostics.is_empty());
        let save_node = built.find(&save).unwrap();
        assert_eq!(save_node.cursor, Some(Cursor::Pointer));
        assert_eq!(save_node.children.len(), 1, "children stay the view's");
        assert_eq!(
            built.find(&NodeKey::new("label")).unwrap().kind,
            Node::text("label", "Store").kind
        );

        assert!(overrides.remove(&save));
        assert!(!overrides.remove(&save));
        let mut built = tree();
        overrides.apply(&mut built, &mut diagnostics);
        assert_eq!(built.find(&save).unwrap().cursor, None);
    }

    #[test]
    fn a_patch_that_stopped_fitting_is_reported_and_the_node_is_left_as_the_view_built_it() {
        let mut overrides = Overrides::default();
        let save = NodeKey::new("save");
        overrides.patches.insert(save, vec![json!({"layout": {"gap": "wide"}})]);
        let (mut built, mut diagnostics) = (tree(), Diagnostics::default());
        overrides.apply(&mut built, &mut diagnostics);
        assert!(diagnostics.has(Code::OverrideRejected));
        assert_eq!(built, tree());
    }
}
