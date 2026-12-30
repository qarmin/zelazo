//! Where in a row a node is, the same for every row: rows are often keyed by names from the data, so their keys have
//! nothing in common to know one fault of all of them by.

use std::{collections::HashMap, fmt::Write as _};

use zelazo_ir::{Node, NodeKey, Role, numberless};
use zelazo_theme::Color;

use super::{DesignLint, DesignRules, LintGroup, lint::Shape};
use crate::{HarnessError, harness::HarnessCore};

/// The two colors of a text hard to read, and whether only fading makes it so: one change of a color puts all its texts
/// right, whatever their keys.
fn faint_colors(lint: &DesignLint) -> Option<(Color, Color, bool)> {
    match lint {
        DesignLint::LowContrast {
            ink, ground, faded_by, ..
        } => Some((*ink, *ground, faded_by.is_some())),
        _ => None,
    }
}

fn is_row(node: &Node) -> bool {
    matches!(node.role, Role::ListItem | Role::Row | Role::TreeItem)
}

impl HarnessCore {
    /// The way from the box around the outermost row to the node, `None` for a node in no row.
    pub(crate) fn place_in_row(&self, key: &NodeKey) -> Option<String> {
        let lineage = self.lineage(key);
        let row = lineage.iter().position(|node| is_row(node))?;
        let around = lineage.get(row.checked_sub(1)?)?;
        let mut place = around.key.to_string();
        for pair in lineage.get(row - 1..)?.windows(2) {
            let [parent, node] = pair else { continue };
            let _ = write!(place, "/{}", node.role.as_str());
            if !is_row(node) {
                let index = parent.children.iter().position(|child| child.key == node.key);
                let _ = write!(place, "{}", index.unwrap_or_default());
            }
        }
        Some(place)
    }

    /// What the same fault has in every row of a list: its kind and where in the row it is, or the key without the
    /// numbers in it.
    pub(super) fn shape_of(&self, lint: &DesignLint) -> Shape {
        let place = self.place_in_row(&NodeKey::new(lint.key()));
        (
            std::mem::discriminant(lint),
            place.unwrap_or_else(|| numberless(lint.key())),
        )
    }

    pub(crate) fn group_lints(&self, lints: Vec<DesignLint>) -> Vec<LintGroup> {
        let mut places = HashMap::new();
        let mut colors = HashMap::new();
        let mut groups: Vec<LintGroup> = Vec::new();
        for lint in lints {
            let pair = faint_colors(&lint);
            let alike = pair.and_then(|pair| colors.get(&pair).copied());
            let place = *places
                .entry(self.shape_of(&lint))
                .or_insert(alike.unwrap_or(groups.len()));
            if let Some(pair) = pair {
                colors.entry(pair).or_insert(place);
            }
            match groups.get_mut(place) {
                Some(group) => group.also.push(lint.key().to_owned()),
                None => groups.push(LintGroup { lint, also: Vec::new() }),
            }
        }
        groups
    }

    /// [`HarnessCore::design_lints`] with the same fault in many rows told once.
    pub fn grouped_design_lints(&mut self, rules: &DesignRules) -> Result<Vec<LintGroup>, HarnessError> {
        let lints = self.design_lints(rules)?;
        Ok(self.group_lints(lints))
    }
}
