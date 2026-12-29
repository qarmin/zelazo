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

impl CheckState {
    /// The state of a check box over several others: on when all are, mixed when only some are.
    pub fn of_all(items: impl IntoIterator<Item = bool>) -> Self {
        let mut items = items.into_iter();
        let Some(first) = items.next() else {
            return Self::Off;
        };
        if items.all(|item| item == first) {
            first.into()
        } else {
            Self::Mixed
        }
    }
}

impl From<bool> for CheckState {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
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

impl From<f64> for Value {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

/// What the number of a node can be, for who sets it without seeing the control: a screen reader, a script. `None`
/// where there is no end, or no step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
}

impl Limits {
    /// From `min` to `max`, where an infinite end is no end, by `step`, where 0 is no step.
    pub fn new(min: f64, max: f64, step: f64) -> Self {
        Self {
            min: Some(min).filter(|min| min.is_finite()),
            max: Some(max).filter(|max| max.is_finite()),
            step: Some(step).filter(|step| step.is_finite() && *step > 0.0),
        }
    }

    pub(crate) fn numbers(&self) -> [Option<f64>; 3] {
        [self.min, self.max, self.step]
    }
}

/// What a node is a part of or is made of, for who does not see it: a screen reader ("3 of 10000"), a script. Only
/// what the tree does not show itself: the items of a list that is built whole are counted there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Extent {
    /// What the number of the node can be; on a text field it says that its text is a number.
    Number(Limits),
    /// The node holds `count` items, of which only those in sight may be in the tree; of `many` any number can be
    /// selected.
    Items { count: usize, many: bool },
    /// The node is the item at this place, from 0, of what holds it.
    Item(usize),
    /// The node is an item of a tree at this depth, from 0.
    Level(usize),
    /// The node is the item at the place `at` of what holds it and at this depth of the tree the items are, both from
    /// 0: a row of a table whose rows are a tree.
    Branch { at: usize, level: usize },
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
    /// The item the keys go on from in a table or a dropdown that has the focus itself, when it is not simply the selected one.
    #[serde(skip_serializing_if = "is_false")]
    pub current: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(skip_serializing_if = "is_false")]
    pub invalid: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub busy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extent: Option<Box<Extent>>,
    /// A text field whose text can be selected and copied but not changed.
    #[serde(skip_serializing_if = "is_false")]
    pub read_only: bool,
}

impl State {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// What the number of the node can be, if it holds one.
    pub fn limits(&self) -> Option<&Limits> {
        match self.extent.as_deref() {
            Some(Extent::Number(limits)) => Some(limits),
            _ => None,
        }
    }
}
