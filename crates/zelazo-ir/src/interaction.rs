use serde::{Deserialize, Serialize};

use crate::key::NodeKey;

/// Which node the pointer is over, which one is held down and which one has keyboard focus.
/// It lives outside the view, so the tree stays a pure function of the application state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interaction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover: Option<NodeKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressed: Option<NodeKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<NodeKey>,
    /// The focus ring is drawn: focus came from the keyboard or a test, not from a pointer press (CSS `:focus-visible`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub focus_visible: bool,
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
            pressed: None,
            focus: Some(NodeKey::new("b")),
            focus_visible: false,
        };
        let json = serde_json::to_string(&active).unwrap();
        assert_eq!(json, "{\"hover\":\"a\",\"focus\":\"b\"}");
        assert_eq!(serde_json::from_str::<Interaction>(&json).unwrap(), active);
        assert!(!active.is_idle() && Interaction::default().is_idle());
    }
}
