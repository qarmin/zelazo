use serde::{Deserialize, Serialize};
use zelazo_ir::{Diagnostic, DiagnosticGroup, Layer, MORE_LIKE_IT, NodeKey, numberless};

use crate::tree::{TreeDump, TreeNode};

/// Which check a problem broke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// A diagnostic the harness policy fails on, a stale memory or a repaint that differs from a full render.
    Framework,
    /// The view or an update panicked.
    Panic,
    /// The keyboard focus is on a node that is hidden or disabled.
    FocusOnUnusable,
    /// A modal is open and nothing in it can be pressed or hears a key: no way out.
    ModalWithoutExit,
    /// A control was pressed, sent no message and nothing on screen changed.
    DeadControl,
    /// A control on screen that no press ever reached, since something always lay over it.
    UnreachableControl,
    /// A check box, switch, radio button, slider or text field that sent its messages and never showed another value,
    /// while nothing else on screen changed either: `update` does not store what it is told.
    StuckValue,
    /// A control that was used came back under another key, as one whose key is made of its text does: it lost the
    /// focus and the caret.
    UnstableKey,
    /// The application's own check over its state.
    App,
    /// Neither Tab, Shift+Tab nor Escape and Tab move the focus away from this control: a keyboard trap.
    KeyboardTrap,
    /// A control looks destructive (its words, the danger color) and is not marked `Element::destructive`.
    UnmarkedDestructive,
    /// What `Explore::design` looks for: text hard to read, a control too small for a finger, a screen built under
    /// another.
    Design,
    /// On live data the run did not start: controls on the first screen look destructive and are not marked.
    Refused,
}

impl Rule {
    /// A warning is reported but does not end the run.
    pub fn is_warning(self) -> bool {
        matches!(
            self,
            Self::DeadControl
                | Self::UnreachableControl
                | Self::StuckValue
                | Self::UnstableKey
                | Self::UnmarkedDestructive
                | Self::Design
        )
    }
}

/// Where in a row of a list, a table or a tree something is wrong, and what: the same for all rows, while what they say
/// and their keys differ with the data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowPlace {
    pub path: String,
    pub fault: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    /// The step after which it was seen, counted from 0; `None` before the first step.
    pub step: Option<usize>,
    pub rule: Rule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeKey>,
    pub detail: String,
    #[serde(skip)]
    pub(crate) place: Option<RowPlace>,
}

impl Problem {
    pub(crate) fn new(step: Option<usize>, rule: Rule, node: Option<NodeKey>, detail: String) -> Self {
        Self {
            step,
            rule,
            node,
            detail,
            place: None,
        }
    }

    pub(super) fn in_row(mut self, path: Option<String>, fault: &str) -> Self {
        self.place = path.map(|path| RowPlace {
            path,
            fault: fault.to_owned(),
        });
        self
    }

    /// What it is told of once by. Faults of the framework and of the design are those of every row alike, and how many
    /// rows have them changes from step to step.
    pub(super) fn kind(&self) -> (Rule, Option<String>, String) {
        if let Some(RowPlace { path, fault }) = &self.place {
            return (self.rule, Some(path.clone()), fault.clone());
        }
        let key = self.node.as_ref().map(NodeKey::as_str);
        match self.rule {
            Rule::DeadControl | Rule::UnreachableControl => (self.rule, key.map(str::to_owned), String::new()),
            Rule::Framework | Rule::Design => {
                let words = self.detail.split(MORE_LIKE_IT).next().unwrap_or_default();
                // The words name the first of the rows, which is another one in the next step.
                let words = key.map_or_else(|| words.to_owned(), |key| words.replace(key, ""));
                // So are the colors a text has now, on a slider that fades it.
                let words: Vec<&str> = words.split(' ').filter(|word| !word.starts_with('#')).collect();
                (self.rule, key.map(numberless), numberless(&words.join(" ")))
            }
            Rule::UnmarkedDestructive => (self.rule, key.map(numberless), self.detail.clone()),
            _ => (self.rule, key.map(str::to_owned), self.detail.clone()),
        }
    }
}

pub(crate) fn framework(
    step: Option<usize>,
    failures: &[Diagnostic],
    place_in_row: impl Fn(&NodeKey) -> Option<String>,
) -> Vec<Problem> {
    DiagnosticGroup::of(failures)
        .into_iter()
        .map(|found| {
            let key = found.first.key();
            Problem::new(step, Rule::Framework, key.cloned(), found.to_string())
                .in_row(key.and_then(&place_in_row), found.first.code.as_str())
        })
        .collect()
}

pub(crate) fn ui(step: Option<usize>, tree: &TreeDump) -> Vec<Problem> {
    let mut found = Vec::new();
    if let Some(node) = tree.nodes.iter().find(|node| node.focused)
        && (!node.visible || node.state.disabled)
    {
        let why = if node.state.disabled { "disabled" } else { "hidden" };
        found.push(Problem::new(
            step,
            Rule::FocusOnUnusable,
            Some(node.key.clone()),
            format!("the focus is on a {why} node"),
        ));
    }
    if let Some(modal) = top_modal(tree)
        && !tree
            .nodes
            .iter()
            .any(|node| node.idx.starts_with(&modal.idx) && usable(node) && node.interactive)
    {
        found.push(Problem::new(
            step,
            Rule::ModalWithoutExit,
            Some(modal.key.clone()),
            "an open modal has nothing enabled to press or to hear a key".to_owned(),
        ));
    }
    found
}

/// Shown, enabled and inside the window: what a person can see and use, wherever it lies under other nodes.
pub(crate) fn usable(node: &TreeNode) -> bool {
    node.visible && node.on_screen && !node.state.disabled && !node.rect.is_empty()
}

/// The last outermost visible node on the modal layer: the dialog on top.
pub(crate) fn top_modal(tree: &TreeDump) -> Option<&TreeNode> {
    tree.nodes.iter().rev().find(|node| {
        node.visible
            && node.layer == Layer::Modal
            && node
                .parent
                .and_then(|parent| tree.nodes.get(parent))
                .is_none_or(|parent| parent.layer != Layer::Modal)
    })
}
