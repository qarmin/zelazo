//! Controls whose value stays whatever a person does: the message arrives and `update` does not store it.

use std::collections::HashMap;

use zelazo_ir::{CheckState, NodeKey, Role, State, Value};

use crate::{
    explore::{
        action::{Action, Press},
        rules::{Problem, Rule},
    },
    tree::{TreeDump, TreeNode},
};

/// What a control was given that should have changed its value.
#[derive(Clone, Copy)]
enum Given {
    Press,
    /// A field may take only digits, or only letters, so each is counted apart.
    Digits,
    Letters,
    Key,
}

/// What came of the attempts on one control.
#[derive(Default)]
struct Attempts {
    presses: u32,
    digits: u32,
    letters: u32,
    keys: u32,
    /// The state after the last attempt: an answer of a service may come later than the step.
    last: State,
    changed: bool,
}

impl Attempts {
    const ENOUGH: u32 = 2;

    fn are_enough(&self) -> bool {
        self.presses >= Self::ENOUGH || self.keys >= Self::ENOUGH || (self.digits > 0 && self.letters > 0)
    }
}

#[derive(Default)]
pub(crate) struct StuckValues(HashMap<NodeKey, Attempts>);

impl StuckValues {
    /// Notes a step that was carried out.
    pub(crate) fn note(&mut self, action: &Action, before: &TreeDump, after: &TreeDump) {
        let Some(key) = action.node() else {
            return;
        };
        let Some(node) = node_of(before, key) else {
            return;
        };
        let Some(given) = should_change(action, node) else {
            return;
        };
        let attempts = self.0.entry(key.clone()).or_insert_with(|| Attempts {
            last: node.state.clone(),
            ..Attempts::default()
        });
        attempts.changed |= attempts.last != node.state || !says_the_same(before, after);
        match given {
            Given::Press => attempts.presses += 1,
            Given::Digits => attempts.digits += 1,
            Given::Letters => attempts.letters += 1,
            Given::Key => attempts.keys += 1,
        }
        if let Some(node) = node_of(after, key) {
            attempts.last = node.state.clone();
        }
    }

    /// The controls that never changed, in the order of their keys; `tree` is the last one.
    pub(crate) fn problems(self, tree: &TreeDump) -> Vec<Problem> {
        let mut stuck: Vec<NodeKey> = self
            .0
            .into_iter()
            .filter(|(key, attempts)| {
                attempts.are_enough()
                    && !attempts.changed
                    && node_of(tree, key).is_none_or(|node| node.state == attempts.last)
            })
            .map(|(key, _)| key)
            .collect();
        stuck.sort();
        let detail = "pressed, typed into or moved by keys, it sent its message and still shows the value it had: \
                      update has to store the new value, the view only shows it";
        stuck
            .into_iter()
            .map(|key| Problem::new(None, Rule::StuckValue, Some(key), detail.to_owned()))
            .collect()
    }
}

/// Whether both trees say the same in words and states. Places and nodes without either are left out: a field that
/// loses the focus loses its caret.
fn says_the_same(before: &TreeDump, after: &TreeDump) -> bool {
    let said = |tree: &TreeDump| {
        tree.nodes
            .iter()
            .filter(|node| node.visible && (node.name.is_some() || node.text.is_some() || !node.state.is_default()))
            .map(|node| {
                (
                    node.key.clone(),
                    node.name.clone(),
                    node.text.clone(),
                    node.state.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    said(before) == said(after)
}

fn node_of<'a>(tree: &'a TreeDump, key: &NodeKey) -> Option<&'a TreeNode> {
    tree.nodes.iter().find(|node| node.key == *key)
}

/// What `action` gives the control, when every control of its kind has to show another value after it.
fn should_change(action: &Action, node: &TreeNode) -> Option<Given> {
    match action {
        Action::Click { .. } => {
            let checked = node.state.checked?;
            let chosen_already = node.role == Role::RadioButton && checked == CheckState::On;
            (!chosen_already).then_some(Given::Press)
        }
        Action::Type { text, .. } => {
            matches!(node.state.value, Some(Value::Text(_))).then_some(())?;
            if text.chars().any(char::is_alphabetic) {
                Some(Given::Letters)
            } else {
                text.chars().any(|c| c.is_ascii_digit()).then_some(Given::Digits)
            }
        }
        Action::Key {
            press:
                Press::Left
                | Press::Right
                | Press::Up
                | Press::Down
                | Press::Home
                | Press::End
                | Press::PageUp
                | Press::PageDown,
            ..
        } => {
            let Some(Value::Number(value)) = node.state.value else {
                return None;
            };
            let limits = node.state.limits()?;
            let inside = limits.min.is_some_and(|min| value > min) && limits.max.is_some_and(|max| value < max);
            (node.role == Role::Slider && inside).then_some(Given::Key)
        }
        _ => None,
    }
}
