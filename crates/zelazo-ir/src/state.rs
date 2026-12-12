use serde::{Deserialize, Serialize};

use crate::node::is_false;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CheckState {
    Off,
    On,
    Mixed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Value {
    Text(String),
    Number(f64),
}

impl Value {
    pub fn is_finite(&self) -> bool {
        match self {
            Self::Text(_) => true,
            Self::Number(number) => number.is_finite(),
        }
    }
}

/// State the application declares; hover, focus and scroll live in the framework store and are added by the inspector.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct State {
    #[serde(skip_serializing_if = "is_false")]
    pub disabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<CheckState>,
    #[serde(skip_serializing_if = "is_false")]
    pub selected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(skip_serializing_if = "is_false")]
    pub invalid: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub busy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// A text field whose text can be selected and copied but not changed.
    #[serde(skip_serializing_if = "is_false")]
    pub read_only: bool,
}

impl State {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
