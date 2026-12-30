use std::collections::BTreeMap;

use zelazo_ir::{EventKind, tokens::color};

use crate::tree::{TreeDump, TreeNode};

/// Words that name an action which destroys or resets something, in English and Polish, compared as whole words.
const WORDS: [&str; 24] = [
    "delete",
    "remove",
    "erase",
    "wipe",
    "purge",
    "destroy",
    "reset",
    "format",
    "factory",
    "uninstall",
    "overwrite",
    "discard",
    "usuń",
    "usun",
    "skasuj",
    "kasuj",
    "wyczyść",
    "wymaż",
    "resetuj",
    "formatuj",
    "zresetuj",
    "sformatuj",
    "odinstaluj",
    "nadpisz",
];

/// Controls that look destructive and are not marked so, by index in the tree, with what gave them away: a word
/// above in their name or text, or the danger color on them. A guess, so it only warns or, on live data, holds back.
pub(crate) fn suspects(tree: &TreeDump) -> BTreeMap<usize, String> {
    let mut found = BTreeMap::new();
    for (index, node) in tree.nodes.iter().enumerate() {
        let Some(control) = control_of(tree, index) else {
            continue;
        };
        if found.contains_key(&control) {
            continue;
        }
        let words = [node.name.as_deref(), node.text.as_deref()]
            .into_iter()
            .flatten()
            .find_map(destructive_word);
        let reason = match words {
            Some(word) => Some(format!("the word {word:?}")),
            None => (node.foreground.as_deref() == Some(color::DANGER)).then(|| "the danger color".to_owned()),
        };
        if let Some(reason) = reason {
            found.insert(control, reason);
        }
    }
    found
}

/// The nearest node at or above `index` a press acts on, unless it is marked destructive; a page that only hears keys
/// is no control, so a danger-colored message in it suspects nothing.
fn control_of(tree: &TreeDump, mut index: usize) -> Option<usize> {
    loop {
        let node: &TreeNode = tree.nodes.get(index)?;
        if node.destructive {
            return None;
        }
        let pressed =
            |kind: &EventKind| matches!(kind, EventKind::Press | EventKind::PointerDown | EventKind::DoublePress);
        if node.listens.iter().any(pressed) {
            return Some(index);
        }
        index = node.parent?;
    }
}

fn destructive_word(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    lower
        .split_whitespace()
        .filter(|part| !is_a_name(part))
        .flat_map(|part| part.split(|c: char| !c.is_alphanumeric()))
        .find_map(|word| WORDS.iter().find(|&&known| known == word).copied())
}

/// Whether `part` is the name of a file or of something in code (`FORMAT.md`, `remove_all`), which asks for nothing.
fn is_a_name(part: &str) -> bool {
    part.trim_matches(|c: char| !c.is_alphanumeric()).contains(['.', '_'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_in_the_name_of_a_file_is_no_action() {
        for (text, word) in [
            ("Delete...", Some("delete")),
            ("Format (quick)", Some("format")),
            ("Remove/erase", Some("remove")),
            ("Changes of docs/FORMAT.md", None),
            ("remove_all", None),
            ("Delete FORMAT.md.", Some("delete")),
        ] {
            assert_eq!(destructive_word(text), word, "{text}");
        }
    }
}
