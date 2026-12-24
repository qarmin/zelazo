use std::{collections::HashMap, fmt};

use serde::{Deserialize, Serialize};

use crate::tree::{TreeDump, TreeNode};

/// Moves and size changes smaller than this are rounding, not a change of the screen.
const TOLERANCE: f32 = 0.01;

/// One difference between two tree dumps of a screen, in the words of someone who looks at it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TreeChange {
    Added {
        node: String,
        path: String,
    },
    Removed {
        node: String,
        path: String,
    },
    /// The node stands elsewhere; `inside` nodes under it moved with it and are not listed.
    Moved {
        node: String,
        path: String,
        dx: f32,
        dy: f32,
        inside: usize,
    },
    Resized {
        node: String,
        path: String,
        dw: f32,
        dh: f32,
    },
    /// A field of the node has another value: `text`, `name`, `role`, `state`, `visible`, `foreground`, ...
    Changed {
        node: String,
        path: String,
        field: String,
        before: String,
        after: String,
    },
}

fn pixels(value: f32) -> String {
    let rounded = (value.abs() * 100.0).round() / 100.0;
    format!("{rounded} px")
}

impl fmt::Display for TreeChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Added { node, .. } => write!(f, "{node} appeared"),
            Self::Removed { node, .. } => write!(f, "{node} disappeared"),
            Self::Moved {
                node, dx, dy, inside, ..
            } => {
                let mut ways = Vec::new();
                if dx.abs() >= TOLERANCE {
                    ways.push(format!("{} {}", pixels(*dx), if *dx > 0.0 { "right" } else { "left" }));
                }
                if dy.abs() >= TOLERANCE {
                    ways.push(format!("{} {}", pixels(*dy), if *dy > 0.0 { "down" } else { "up" }));
                }
                write!(f, "{node} moved {}", ways.join(" and "))?;
                match inside {
                    0 => Ok(()),
                    count => write!(f, " (with {count} nodes inside)"),
                }
            }
            Self::Resized { node, dw, dh, .. } => {
                let mut ways = Vec::new();
                if dw.abs() >= TOLERANCE {
                    ways.push(format!(
                        "{} {}",
                        pixels(*dw),
                        if *dw > 0.0 { "wider" } else { "narrower" }
                    ));
                }
                if dh.abs() >= TOLERANCE {
                    ways.push(format!(
                        "{} {}",
                        pixels(*dh),
                        if *dh > 0.0 { "taller" } else { "shorter" }
                    ));
                }
                write!(f, "{node} became {}", ways.join(" and "))
            }
            Self::Changed {
                node,
                field,
                before,
                after,
                ..
            } => write!(f, "{node}: {field} {before} -> {after}"),
        }
    }
}

/// How a screen differs from what it was: what a test of regressions prints, and what an agent reads after an
/// input instead of the whole tree.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TreeDiff {
    pub changes: Vec<TreeChange>,
}

impl TreeDiff {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// One line per change.
    pub fn lines(&self) -> Vec<String> {
        self.changes.iter().map(ToString::to_string).collect()
    }
}

impl fmt::Display for TreeDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("no differences");
        }
        f.write_str(&self.lines().join("\n"))
    }
}

/// What a person would call the node: its role, what it says, its key.
pub(crate) fn described(node: &TreeNode) -> String {
    let said = node
        .name
        .as_deref()
        .or(node.text.as_deref())
        .filter(|said| !said.is_empty());
    match said {
        Some(said) => format!("{} {said:?} ({})", node.role.as_str(), node.key),
        None => format!("{} ({})", node.role.as_str(), node.key),
    }
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn fields(node: &TreeNode) -> [(&'static str, String); 14] {
    let quoted = |text: &Option<String>| {
        text.as_ref()
            .map_or_else(|| "none".to_owned(), |text| format!("{text:?}"))
    };
    // A dump without colors has nothing to say about them, so two such dumps never differ in them.
    let paint = node.paint.clone().unwrap_or_default();
    [
        ("text", quoted(&node.text)),
        ("name", quoted(&node.name)),
        ("description", quoted(&node.description)),
        ("role", node.role.as_str().to_owned()),
        ("state", json(&node.state)),
        ("visible", node.visible.to_string()),
        ("interactive", node.interactive.to_string()),
        ("layer", json(&node.layer)),
        ("foreground", quoted(&node.foreground)),
        ("typography", quoted(&node.typography)),
        ("points", node.points.as_ref().map_or_else(|| "none".to_owned(), json)),
        ("fill", quoted(&paint.fill)),
        ("border", quoted(&paint.border)),
        ("ink", quoted(&paint.ink)),
    ]
}

impl TreeDump {
    /// What changed from this dump to `after`. Nodes are matched by their path of keys; a node that moved together
    /// with the node it is in is counted there instead of being listed.
    pub fn diff(&self, after: &Self) -> TreeDiff {
        let before_by_path: HashMap<&str, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.path.as_str(), index))
            .collect();
        let after_paths: HashMap<&str, usize> = after
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.path.as_str(), index))
            .collect();
        let mut changes = Vec::new();
        // A subtree that is gone or new is named once, by its top node.
        let top_only = |nodes: &[TreeNode], node: &TreeNode, other: &HashMap<&str, usize>| {
            node.parent
                .and_then(|parent| nodes.get(parent))
                .is_none_or(|parent| other.contains_key(parent.path.as_str()))
        };
        for node in &self.nodes {
            if !after_paths.contains_key(node.path.as_str()) && top_only(&self.nodes, node, &after_paths) {
                changes.push(TreeChange::Removed {
                    node: described(node),
                    path: node.path.clone(),
                });
            }
        }
        // Per node of `after`: how far it moved, and the index of the change that reports its move.
        let mut moves: Vec<Option<(f32, f32, usize)>> = vec![None; after.nodes.len()];
        // Nodes disabled or enabled here: their text color and that of what is inside them follow, not said again.
        let mut toggled: Vec<&str> = Vec::new();
        for (index, node) in after.nodes.iter().enumerate() {
            let Some(old) = before_by_path
                .get(node.path.as_str())
                .and_then(|at| self.nodes.get(*at))
            else {
                if top_only(&after.nodes, node, &before_by_path) {
                    changes.push(TreeChange::Added {
                        node: described(node),
                        path: node.path.clone(),
                    });
                }
                continue;
            };
            let (dx, dy) = (node.rect.x - old.rect.x, node.rect.y - old.rect.y);
            if dx.abs() >= TOLERANCE || dy.abs() >= TOLERANCE {
                let carried = node
                    .parent
                    .and_then(|parent| moves.get(parent).copied().flatten())
                    .filter(|(px, py, _)| (px - dx).abs() < TOLERANCE && (py - dy).abs() < TOLERANCE);
                if let Some((_, _, reported)) = carried {
                    if let Some(TreeChange::Moved { inside, .. }) = changes.get_mut(reported) {
                        *inside += 1;
                    }
                    if let Some(slot) = moves.get_mut(index) {
                        *slot = Some((dx, dy, reported));
                    }
                } else {
                    if let Some(slot) = moves.get_mut(index) {
                        *slot = Some((dx, dy, changes.len()));
                    }
                    changes.push(TreeChange::Moved {
                        node: described(node),
                        path: node.path.clone(),
                        dx,
                        dy,
                        inside: 0,
                    });
                }
            }
            let (dw, dh) = (node.rect.width - old.rect.width, node.rect.height - old.rect.height);
            if dw.abs() >= TOLERANCE || dh.abs() >= TOLERANCE {
                changes.push(TreeChange::Resized {
                    node: described(node),
                    path: node.path.clone(),
                    dw,
                    dh,
                });
            }
            // A node that was disabled or enabled says so once, not again as "interactive" or in its label.
            let switched = old.state.disabled != node.state.disabled;
            if switched {
                toggled.push(node.path.as_str());
            }
            let inside_switched = toggled
                .iter()
                .any(|outer| node.path.strip_prefix(outer).is_some_and(|rest| rest.starts_with('/')));
            for ((field, before), (_, now)) in fields(old).into_iter().zip(fields(node)) {
                let follows =
                    (switched && field == "interactive") || ((switched || inside_switched) && field == "foreground");
                if before != now && !follows {
                    changes.push(TreeChange::Changed {
                        node: described(node),
                        path: node.path.clone(),
                        field: field.to_owned(),
                        before,
                        after: now,
                    });
                }
            }
        }
        if self.theme != after.theme {
            changes.push(TreeChange::Changed {
                node: "window".to_owned(),
                path: String::new(),
                field: "theme".to_owned(),
                before: self.theme.clone(),
                after: after.theme.clone(),
            });
        }
        if (self.window.width, self.window.height) != (after.window.width, after.window.height) {
            changes.push(TreeChange::Changed {
                node: "window".to_owned(),
                path: String::new(),
                field: "size".to_owned(),
                before: format!("{}x{}", self.window.width, self.window.height),
                after: format!("{}x{}", after.window.width, after.window.height),
            });
        }
        TreeDiff {
            changes: crowds(together(changes, after), self, after),
        }
    }
}

/// From this many nodes of one parent moving the same way on, they are one change: a list that scrolled.
const TOGETHER: usize = 3;

fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// What children of one node have in common that is said once: how far they moved, or by how much they grew.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Step {
    Moved(u32, u32),
    Resized(u32, u32),
}

/// Children of one node that all moved, or all changed their size, by the same step are said once, with the node they
/// are in.
fn together(changes: Vec<TreeChange>, after: &TreeDump) -> Vec<TreeChange> {
    let step = |change: &TreeChange| match change {
        TreeChange::Moved { path, dx, dy, .. } => {
            Some((parent_path(path).to_owned(), Step::Moved(dx.to_bits(), dy.to_bits())))
        }
        TreeChange::Resized { path, dw, dh, .. } => {
            Some((parent_path(path).to_owned(), Step::Resized(dw.to_bits(), dh.to_bits())))
        }
        _ => None,
    };
    let mut groups: HashMap<(String, Step), (usize, usize)> = HashMap::new();
    for change in &changes {
        if let Some(group) = step(change) {
            let entry = groups.entry(group).or_default();
            entry.0 += 1;
            if let TreeChange::Moved { inside, .. } = change {
                entry.1 += inside;
            }
        }
    }
    let mut said: HashMap<(String, Step), bool> = HashMap::new();
    let mut kept = Vec::with_capacity(changes.len());
    for change in changes {
        let group = step(&change).filter(|group| groups.get(group).is_some_and(|(count, _)| *count >= TOGETHER));
        let Some(group) = group else {
            kept.push(change);
            continue;
        };
        if said.insert(group.clone(), true).is_some() {
            continue;
        }
        let (count, inside) = groups.get(&group).copied().unwrap_or_default();
        let parent = after
            .nodes
            .iter()
            .find(|node| node.path == group.0)
            .map_or_else(|| "the window".to_owned(), described);
        let node = format!("{count} nodes in {parent}");
        let path = group.0;
        kept.push(match change {
            TreeChange::Resized { dw, dh, .. } => TreeChange::Resized { node, path, dw, dh },
            TreeChange::Moved { dx, dy, .. } => TreeChange::Moved {
                node,
                path,
                dx,
                dy,
                inside,
            },
            other => other,
        });
    }
    kept
}

/// From this many nodes of one parent appearing or going on, they are one change: a page that was swapped.
const CROWD: usize = 6;
/// How many of them are named.
const NAMED: usize = 3;

/// Children of one node that appeared, or went, together are said once: how many, where, and the first few.
fn crowds(changes: Vec<TreeChange>, before: &TreeDump, after: &TreeDump) -> Vec<TreeChange> {
    let group = |change: &TreeChange| match change {
        TreeChange::Added { path, .. } => Some((true, parent_path(path).to_owned())),
        TreeChange::Removed { path, .. } => Some((false, parent_path(path).to_owned())),
        _ => None,
    };
    let mut members: HashMap<(bool, String), Vec<String>> = HashMap::new();
    for change in &changes {
        if let (Some(group), TreeChange::Added { node, .. } | TreeChange::Removed { node, .. }) =
            (group(change), change)
        {
            members.entry(group).or_default().push(node.clone());
        }
    }
    members.retain(|_, nodes| nodes.len() >= CROWD);
    let crowded: Vec<(bool, String)> = members.keys().cloned().collect();
    let mut kept = Vec::with_capacity(changes.len());
    for change in changes {
        let Some(key) = group(&change).filter(|key| crowded.contains(key)) else {
            kept.push(change);
            continue;
        };
        // The first of a crowd takes the list with it, the others find it gone.
        let Some(nodes) = members.remove(&key) else {
            continue;
        };
        let (added, path) = key;
        let dump = if added { after } else { before };
        let parent = dump
            .nodes
            .iter()
            .find(|node| node.path == path)
            .map_or_else(|| "the window".to_owned(), described);
        let named = nodes.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
        let node = format!(
            "{} nodes in {parent} ({named} and {} more)",
            nodes.len(),
            nodes.len() - NAMED
        );
        kept.push(if added {
            TreeChange::Added { node, path }
        } else {
            TreeChange::Removed { node, path }
        });
    }
    kept
}
