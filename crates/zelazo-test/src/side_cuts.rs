//! What a box that clips cuts off at the side: a list value wider than its list, a label wider than its button. The
//! lints tell of cut text; this tells of any node, which looks like a word or a border that stops short.

use std::fmt;

use zelazo_ir::Role;

use crate::{HarnessCore, HarnessError};

/// The border of a dialog lies outside its own clip by about this much.
const TOLERANCE: f32 = 2.5;

/// A node that a box clipping it cuts off at the left or right by `by` units.
#[derive(Clone, Debug, PartialEq)]
pub struct SideCut {
    pub key: String,
    pub role: Role,
    pub by: f32,
}

impl fmt::Display for SideCut {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "{} ({:?}) is cut off by {:.0} units at the side by the box around it",
            self.key, self.role, self.by
        )
    }
}

impl HarnessCore {
    /// The nodes in sight that a clip cuts off at the side. What scrolls sideways, sits in a text field or is a column
    /// of a table (the user narrows those) is meant to be cut and left out; vertical cuts are what scrolling does.
    pub fn side_cuts(&mut self) -> Result<Vec<SideCut>, HarnessError> {
        let tree = self.tree()?;
        let meant_to_be_cut = |mut at: Option<usize>| {
            while let Some(index) = at {
                let Some(node) = tree.nodes.get(index) else {
                    return false;
                };
                if node.role == Role::TextInput || node.scroll.as_ref().is_some_and(|scroll| scroll.max_x > 0.0) {
                    return true;
                }
                at = node.parent;
            }
            false
        };
        Ok(tree
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.visible && node.on_screen && node.role != Role::Group)
            .filter(|(_, node)| node.rect.width > 0.0 && !node.key.as_str().contains("-column-"))
            .filter(|(index, _)| !meant_to_be_cut(Some(*index)))
            .filter_map(|(_, node)| {
                let clip = node.clip?;
                let by = (clip.x - node.rect.x).max(node.rect.right() - clip.right());
                (by > TOLERANCE).then(|| SideCut {
                    key: node.key.to_string(),
                    role: node.role,
                    by,
                })
            })
            .collect())
    }
}
