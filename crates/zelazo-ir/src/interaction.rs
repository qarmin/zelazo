use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};

use crate::{Node, key::NodeKey};

/// Which node the pointer is over, which one is held down and which one has keyboard focus.
/// It lives outside the view, so the tree stays a pure function of the application state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interaction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover: Option<NodeKey>,
    /// The innermost node with a scroll bar the pointer is in, over the bar itself too, where nothing is hovered: its
    /// bar and those around it look hovered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroller: Option<NodeKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressed: Option<NodeKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<NodeKey>,
    /// The focus ring is drawn: focus came from the keyboard or a test, not from a pointer press (CSS `:focus-visible`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub focus_visible: bool,
}

/// A place in the order Tab walks: where the focus is, or where it was before its node went away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusPlace {
    /// This node, which may have the focus or have lost it (disabled, hidden).
    At(NodeKey),
    /// Before the first child of this node.
    Into(NodeKey),
    /// Behind this node and all that is in it.
    Behind(NodeKey),
}

impl FocusPlace {
    pub fn key(&self) -> &NodeKey {
        match self {
            Self::At(key) | Self::Into(key) | Self::Behind(key) => key,
        }
    }

    /// Where `key` of the tree `old` was, told by what is still in `new`: behind the nearest node before it that
    /// stayed, else in the nearest node around it that did.
    pub fn of_gone(key: &NodeKey, old: &Node, new: &Node) -> Option<Self> {
        let lineage = old.lineage(key);
        let mut kept = FxHashSet::default();
        new.visit_indexed(|node, _| {
            kept.insert(&node.key);
        });
        lineage.windows(2).rev().find_map(|pair| {
            let [parent, child] = pair else { return None };
            let before = parent.children.iter().take_while(|sibling| sibling.key != child.key);
            let nearest = before.filter(|sibling| kept.contains(&sibling.key)).last();
            let behind = nearest.map(|sibling| Self::Behind(sibling.key.clone()));
            behind.or_else(|| kept.contains(&parent.key).then(|| Self::Into(parent.key.clone())))
        })
    }
}

impl Interaction {
    pub fn is_idle(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_serializes_to_an_empty_object_and_round_trips() {
        assert_eq!(serde_json::to_string(&Interaction::default()).unwrap(), "{}");
        let active = Interaction {
            hover: Some(NodeKey::new("a")),
            scroller: Some("list".into()),
            pressed: None,
            focus: Some(NodeKey::new("b")),
            focus_visible: false,
        };
        let json = serde_json::to_string(&active).unwrap();
        assert_eq!(json, "{\"hover\":\"a\",\"scroller\":\"list\",\"focus\":\"b\"}");
        assert_eq!(serde_json::from_str::<Interaction>(&json).unwrap(), active);
        assert!(!active.is_idle() && Interaction::default().is_idle());
    }
}
