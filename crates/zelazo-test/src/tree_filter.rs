use crate::tree::{TreeDump, TreeNode};

/// Which nodes of a tree dump a reader wants: a subtree, and of it what a user can read or press.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeFilter {
    /// Only the node at this index path and what is inside it.
    pub within: Option<Vec<u32>>,
    /// Nodes that listen for events.
    pub interactive: bool,
    /// Nodes with a text or a name.
    pub text: bool,
    /// Leave out hidden nodes.
    pub visible: bool,
    /// Keep only what a user sees: nodes that are not hidden and not cut away whole by the boxes they scroll in or by
    /// the window.
    pub on_screen: bool,
}

impl TreeFilter {
    fn keeps(&self, node: &TreeNode) -> bool {
        let inside = self.within.as_ref().is_none_or(|path| node.idx.starts_with(path));
        let wanted = match (self.interactive, self.text) {
            (false, false) => true,
            (interactive, text) => {
                (interactive && node.interactive) || (text && (node.text.is_some() || node.name.is_some()))
            }
        };
        let seen = (!self.visible || node.visible) && (!self.on_screen || (node.visible && node.on_screen));
        inside && wanted && seen
    }
}

impl TreeDump {
    /// The dump with only the nodes the filter keeps; `parent` then names the nearest kept node above.
    #[must_use]
    pub fn filtered(mut self, filter: &TreeFilter) -> Self {
        let mut new_index: Vec<Option<usize>> = Vec::with_capacity(self.nodes.len());
        let mut kept = Vec::new();
        for node in std::mem::take(&mut self.nodes) {
            let parent = node.parent.and_then(|index| new_index.get(index).copied().flatten());
            // The label of a named button says what its button already said.
            let repeats_parent = filter.text
                && !node.interactive
                && node.text.is_some()
                && parent
                    .and_then(|index| kept.get(index))
                    .is_some_and(|above: &TreeNode| above.name == node.text);
            if filter.keeps(&node) && !repeats_parent {
                new_index.push(Some(kept.len()));
                kept.push(TreeNode { parent, ..node });
            } else {
                // Nodes come parents first, so a dropped node hands its own kept ancestor down to its children.
                new_index.push(parent);
            }
        }
        self.nodes = kept;
        self
    }
}
