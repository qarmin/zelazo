//! Controls that come back under another key once they were used: their key is made of what they show.

use std::collections::HashSet;

use zelazo_ir::NodeKey;

use crate::{
    explore::rules::{Problem, Rule},
    tree::{TreeDump, TreeNode},
};

/// Where the controls named so far are: such a control has a new key every time it is used.
#[derive(Default)]
pub(crate) struct UnstableKeys(HashSet<Vec<u32>>);

impl UnstableKeys {
    /// Looks at the control `key` that a step acted on.
    pub(crate) fn note(
        &mut self,
        step: usize,
        key: &NodeKey,
        (before, after): (&TreeDump, &TreeDump),
    ) -> Option<Problem> {
        let used = before.nodes.iter().find(|node| node.key == *key)?;
        let now = after.nodes.iter().find(|node| node.idx == used.idx)?;
        let renamed = now.key != used.key && is_like(used, now) && keys_around(before, used) == keys_around(after, now);
        if !renamed || !self.0.insert(used.idx.clone()) {
            return None;
        }
        let detail = format!(
            "came back as {:?} when it was used, the only key on the screen that changed: it loses the focus, the caret \
             and its scroll offset each time; a key says which control it is, not what it shows",
            now.key.as_str()
        );
        Some(Problem::new(
            Some(step),
            Rule::UnstableKey,
            Some(used.key.clone()),
            detail,
        ))
    }
}

/// Whether both are one control to a person: a button that says something else now may well be another one.
fn is_like(used: &TreeNode, now: &TreeNode) -> bool {
    (used.role, &used.name, used.focusable) == (now.role, &now.name, now.focusable)
        && used.listens == now.listens
        && (used.rect.x.to_bits(), used.rect.y.to_bits()) == (now.rect.x.to_bits(), now.rect.y.to_bits())
}

/// The keys of all nodes but `node` and what is in it.
fn keys_around<'a>(tree: &'a TreeDump, node: &TreeNode) -> Vec<&'a NodeKey> {
    let around = tree.nodes.iter().filter(|other| !other.idx.starts_with(&node.idx));
    around.map(|other| &other.key).collect()
}
