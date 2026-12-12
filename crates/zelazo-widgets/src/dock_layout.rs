//! A dock's arrangement as a versioned JSON document, so an application keeps its layout between runs. Only the
//! tree is saved, not a drag in progress; a layout that names a panel twice is refused, and out-of-range numbers
//! are brought into range.

use std::collections::HashSet;

use crate::dock_state::{DockNode, DockState};

pub const DOCK_LAYOUT_FORMAT: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    format: u32,
    root: DockNode,
    /// The panels in windows of their own, opened again in new windows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    floating: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum DockLayoutError {
    #[error("the dock layout is not valid JSON of its kind: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("dock layout format {0} is unknown, this build reads format {DOCK_LAYOUT_FORMAT}")]
    Format(u32),
    #[error("the panel {0:?} appears more than once")]
    Duplicate(String),
}

fn check(node: &mut DockNode, seen: &mut HashSet<String>) -> Result<(), DockLayoutError> {
    match node {
        DockNode::Tabs { panels, active } => {
            for panel in panels.iter() {
                if !seen.insert(panel.clone()) {
                    return Err(DockLayoutError::Duplicate(panel.clone()));
                }
            }
            *active = (*active).min(panels.len().saturating_sub(1));
        }
        DockNode::Split {
            fraction,
            first,
            second,
            ..
        } => {
            *fraction = if fraction.is_finite() {
                fraction.clamp(0.1, 0.9)
            } else {
                0.5
            };
            check(first, seen)?;
            check(second, seen)?;
        }
    }
    Ok(())
}

impl DockState {
    pub fn layout_json(&self) -> String {
        let saved = Saved {
            format: DOCK_LAYOUT_FORMAT,
            root: self.root.clone(),
            floating: self.floating.iter().map(|floating| floating.panel.clone()).collect(),
        };
        serde_json::to_string_pretty(&saved).unwrap_or_default()
    }

    pub fn from_layout_json(text: &str) -> Result<Self, DockLayoutError> {
        let mut saved: Saved = serde_json::from_str(text)?;
        if saved.format != DOCK_LAYOUT_FORMAT {
            return Err(DockLayoutError::Format(saved.format));
        }
        let mut seen = HashSet::new();
        check(&mut saved.root, &mut seen)?;
        for panel in &saved.floating {
            if !seen.insert(panel.clone()) {
                return Err(DockLayoutError::Duplicate(panel.clone()));
            }
        }
        let mut state = Self::new(saved.root);
        for panel in saved.floating {
            state.float(panel, None);
        }
        Ok(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::split::Split;

    #[test]
    fn a_layout_round_trips_and_bad_ones_are_refused_or_mended() {
        let mut state = DockState::new(DockNode::split(
            Split::Vertical,
            0.7,
            DockNode::tabs(["main", "notes"]),
            DockNode::tabs(["output"]),
        ));
        state.dragging = Some(("notes".into(), 1.0, 2.0));
        let text = state.layout_json();
        let back = DockState::from_layout_json(&text).unwrap();
        assert_eq!(back.root, state.root);
        assert_eq!(back.dragging, None, "a drag is not part of the layout");

        let twice = r#"{"format":1,"root":{"split":{"split":"horizontal","fraction":0.5,
            "first":{"tabs":{"panels":["a"],"active":0}},"second":{"tabs":{"panels":["a"],"active":0}}}}}"#;
        assert!(
            DockState::from_layout_json(twice)
                .unwrap_err()
                .to_string()
                .contains("\"a\"")
        );
        DockState::from_layout_json(r#"{"format":2,"root":{"tabs":{"panels":[],"active":0}}}"#).unwrap_err();
        DockState::from_layout_json(r#"{"format":1,"root":{"tabs":{"panels":[],"active":0}},"x":1}"#).unwrap_err();
        let wild = r#"{"format":1,"root":{"split":{"split":"vertical","fraction":7.0,
            "first":{"tabs":{"panels":["a","b"],"active":9}},"second":{"tabs":{"panels":["c"],"active":0}}}}}"#;
        let mended = DockState::from_layout_json(wild).unwrap();
        let DockNode::Split { fraction, first, .. } = mended.root else {
            panic!("a split")
        };
        assert_eq!(fraction, 0.9);
        assert_eq!(
            *first,
            DockNode::Tabs {
                panels: vec!["a".into(), "b".into()],
                active: 1
            }
        );
    }
}
