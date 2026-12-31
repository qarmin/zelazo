//! Nodes that come back under another key though they are the same thing to a user: their key is made of what they
//! show, or counts something. The framework takes them for new ones, so the focus, the caret, a drag and the scroll
//! offset are lost, and transitions do not run.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use zelazo_ir::{EventKind, Node, NodeKey, Primitive, TextContent, Value, numberless};

use crate::log::Source;

/// Places remembered at most.
const PLACES: usize = 64;
/// A node replaced so often without the user doing anything is no page turned or notice that gave way to the next.
const TIMES: u32 = 3;

/// A node that keeps changing its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenamedNode {
    /// The node around it and which of its children it is.
    pub within: NodeKey,
    pub index: usize,
    pub was: NodeKey,
    pub now: NodeKey,
    /// How often this was seen.
    pub times: u32,
    /// The message the last change came with, without what it carries.
    pub message: String,
    /// The event of this very node the message came of; `None` when the application changed it by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<EventKind>,
    /// It or something in it can have the focus.
    pub focusable: bool,
}

/// What the view about to be built was changed by.
#[derive(Debug, Default)]
struct Pending {
    used: Option<(NodeKey, EventKind, String)>,
    by_itself: Option<String>,
}

/// A place in the view: the node around it and which of its children it is.
type Place = (NodeKey, usize);

#[derive(Debug, Default)]
pub(crate) struct Renames {
    pending: Pending,
    /// The user did something since a node was seen renamed by itself: what comes next may be the answer to it.
    touched: bool,
    places: HashMap<Place, RenamedNode>,
}

impl Renames {
    pub(crate) fn note(&mut self, source: &Source, message: &str) {
        match source {
            Source::Event { key, event } if is_use(*event) => {
                self.touched = true;
                self.pending.used = Some((key.clone(), *event, message.to_owned()));
            }
            Source::Timer | Source::Inbox | Source::Task => {
                self.pending.by_itself.get_or_insert_with(|| message.to_owned());
            }
            Source::Event { .. } | Source::Direct => {}
        }
    }

    pub(crate) fn wants_a_look(&self) -> bool {
        self.pending.used.is_some() || self.pending.by_itself.is_some()
    }

    pub(crate) fn looked(&mut self) {
        self.pending = Pending::default();
    }

    /// Compares the view with the one before it.
    pub(crate) fn look(&mut self, old: &Node, new: &Node) {
        if let Some((key, event, message)) = &self.pending.used {
            if let Some((place, node)) = used_and_renamed(old, new, key) {
                let (used, message) = (Some(*event), message.clone());
                self.found(place, key.clone(), node, used, message);
            }
            return;
        }
        let Some(message) = self.pending.by_itself.clone() else {
            return;
        };
        let renamed = renamed_children(old, new);
        if renamed.is_empty() || std::mem::take(&mut self.touched) {
            return;
        }
        for (place, was, node) in renamed {
            self.found(place, was, node, None, message.clone());
        }
    }

    fn found(&mut self, place: Place, was: NodeKey, node: &Node, used: Option<EventKind>, message: String) {
        let known = self.places.get(&place).filter(|known| known.now == was);
        let times = known.map_or(0, |known| known.times) + 1;
        let used = used.or_else(|| known.and_then(|known| known.used));
        if known.is_none() && self.places.len() >= PLACES {
            return;
        }
        let found = RenamedNode {
            within: place.0.clone(),
            index: place.1,
            was,
            now: node.key.clone(),
            times,
            message,
            used,
            focusable: any_focusable(node),
        };
        self.places.insert(place, found);
    }

    /// Those that were used, and those that came back under another key often enough by themselves.
    pub(crate) fn told(&self) -> Vec<RenamedNode> {
        let all = self.places.values();
        let told = all.filter(|found| found.used.is_some() || found.times >= TIMES);
        let mut told: Vec<RenamedNode> = told.cloned().collect();
        told.sort_by(|a, b| a.now.cmp(&b.now));
        told
    }
}

/// Whether the user did something to the node, and not only near it.
const fn is_use(event: EventKind) -> bool {
    !matches!(
        event,
        EventKind::Visible
            | EventKind::InView
            | EventKind::Hover
            | EventKind::PointerMove
            | EventKind::Focus
            | EventKind::Blur
            | EventKind::PressOutside
            | EventKind::Shortcut
    )
}

/// The node `key` of `old` under its new key, when everything else that changed its key still says the same: otherwise
/// it is a page turned or a row that moved up.
fn used_and_renamed<'a>(old: &Node, new: &'a Node, key: &NodeKey) -> Option<(Place, &'a Node)> {
    let mut found = None;
    let mut stack = vec![(old, new, None)];
    while let Some((before, after, place)) = stack.pop() {
        if before.key == *key && after.key != *key {
            if !is_same_kind(before, after) || numberless_all(&said(before)) != numberless_all(&said(after)) {
                return None;
            }
            found = place.map(|place| (place, after));
            continue;
        }
        if before.key != after.key && (!is_like(before, after) || said(before) != said(after)) {
            return None;
        }
        // Moved out of the old view by a memo: the same nodes.
        if before.children.is_empty() {
            continue;
        }
        if before.children.len() != after.children.len() {
            return None;
        }
        let children = before.children.iter().zip(&after.children).enumerate();
        stack.extend(children.map(|(index, (old, new))| (old, new, Some((after.key.clone(), index)))));
    }
    found.filter(|_| new.find(key).is_none())
}

fn numberless_all(texts: &[String]) -> Vec<String> {
    texts.iter().map(|text| numberless(text)).collect()
}

/// The children of nodes kept from `old` that `new` has under another key and that are the same thing by all signs.
fn renamed_children<'a>(old: &Node, new: &'a Node) -> Vec<(Place, NodeKey, &'a Node)> {
    let mut found = Vec::new();
    let mut stack = vec![(old, new)];
    while let Some((before, after)) = stack.pop() {
        let (olds, news) = (&before.children, &after.children);
        if olds.len() == news.len() {
            let pairs = olds.iter().zip(news);
            let renamed = pairs.clone().enumerate().filter(|(_, (old, new))| old.key != new.key);
            let renamed: Vec<_> = renamed.collect();
            let alone = renamed.len() == 1;
            let stayed: HashSet<&NodeKey> = renamed.iter().map(|(_, (_, new))| &new.key).collect();
            let the_same = |(_, (old, new)): &(usize, (&Node, &Node))| {
                !stayed.contains(&old.key) && is_like(old, new) && shows_the_same(old, new, alone)
            };
            if renamed.iter().all(the_same) {
                let places = renamed.iter().map(|(index, (old, new))| {
                    let place = (after.key.clone(), *index);
                    (place, old.key.clone(), *new)
                });
                found.extend(places);
            }
            stack.extend(pairs.filter(|(old, new)| old.key == new.key && !old.children.is_empty()));
            continue;
        }
        let same = |(old, new): &(&'_ Node, &'a Node)| old.key == new.key;
        let start = olds.iter().zip(news).take_while(same).count();
        stack.extend(olds.iter().zip(news).take(start));
        let shorter = olds.len().min(news.len());
        let end = olds.iter().rev().zip(news.iter().rev()).take(shorter - start);
        stack.extend(end.take_while(same));
    }
    found
}

/// The same kind of thing by itself, whatever is in it: an empty field has other parts than one with letters.
fn is_same_kind(old: &Node, new: &Node) -> bool {
    let same_kind = match (&old.kind, &new.kind) {
        (Primitive::Image(old), Primitive::Image(new)) => old == new,
        (old, new) => std::mem::discriminant(old) == std::mem::discriminant(new),
    };
    same_kind && (old.role, old.listens, old.layer) == (new.role, new.listens, new.layer)
}

/// The same kind of thing down to the last node, whatever its texts and values are.
fn is_like(old: &Node, new: &Node) -> bool {
    is_same_kind(old, new)
        && old.children.len() == new.children.len()
        && old
            .children
            .iter()
            .zip(&new.children)
            .all(|(old, new)| is_like(old, new))
}

/// Whether most of the texts stayed, or (`alone`, when nothing beside it changed its key) the key says what the node
/// shows. A line of a log that gave way to the next one has neither.
fn shows_the_same(old: &Node, new: &Node, alone: bool) -> bool {
    let (before, after) = (texts(old), texts(new));
    let same = before.iter().zip(&after).filter(|(old, new)| old == new).count();
    if same > 0 && same * 2 >= before.len().max(after.len()) {
        return true;
    }
    alone && says_what_is_shown(&old.key, &new.key, &before) && says_what_is_shown(&new.key, &old.key, &after)
}

fn words(text: &str) -> impl Iterator<Item = String> {
    let words = text.split(|letter: char| !letter.is_alphanumeric());
    words.filter(|word| !word.is_empty()).map(str::to_lowercase)
}

/// Whether a part of `key` that `other` does not have is among the words shown.
fn says_what_is_shown(key: &NodeKey, other: &NodeKey, shown: &[String]) -> bool {
    let shared: Vec<String> = words(other.as_str()).collect();
    words(key.as_str())
        .filter(|part| !shared.contains(part))
        .any(|part| shown.iter().any(|text| words(text).any(|word| word == part)))
}

/// What the node is called; the texts in it when it has no name.
fn said(node: &Node) -> Vec<String> {
    match &node.name {
        Some(name) => vec![literal(name)],
        None => texts(node),
    }
}

fn literal(text: &TextContent) -> String {
    let (TextContent::Literal(text) | TextContent::Message(text)) = text else {
        return String::new();
    };
    text.clone()
}

/// What the node shows, without its controls: every notice has the same button that closes it.
fn texts(node: &Node) -> Vec<String> {
    let mut texts = Vec::new();
    let mut stack = vec![node];
    while let Some(next) = stack.pop() {
        texts.extend(next.name.as_ref().map(literal));
        if let Primitive::Text(text) = &next.kind {
            texts.push(literal(text));
        }
        texts.extend(next.state.value.as_ref().map(|value| match value {
            Value::Text(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => String::new(),
        }));
        stack.extend(next.children.iter().rev().filter(|child| !child.listens.takes_focus()));
    }
    texts.retain(|text| !text.trim().is_empty());
    texts
}

fn any_focusable(node: &Node) -> bool {
    node.listens.takes_focus() || node.children.iter().any(any_focusable)
}
