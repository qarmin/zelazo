use zelazo_ir::{Node, NodeKey, Primitive, TextContent};

use crate::error::HarnessError;
use crate::harness::HarnessCore;
use crate::selector::Find;

fn shown(content: &TextContent) -> &str {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => text,
        _ => "",
    }
}

fn own_texts(node: &Node) -> impl Iterator<Item = &str> {
    let text = match &node.kind {
        Primitive::Text(content) => Some(shown(content)),
        _ => None,
    };
    text.into_iter().chain(node.name.as_ref().map(shown))
}

fn says(node: &Node, find: &Find, inside: bool) -> bool {
    let fits = |text: &str| {
        find.text.as_deref().is_none_or(|whole| text == whole)
            && find.contains.as_deref().is_none_or(|part| text.contains(part))
    };
    own_texts(node).any(fits) || (inside && node.children.iter().any(|child| says(child, find, true)))
}

fn matches(node: &Node, find: &Find) -> bool {
    let wants_text = find.text.is_some() || find.contains.is_some();
    find.role.is_none_or(|role| node.role == role) && (!wants_text || says(node, find, find.role.is_some()))
}

fn collect<'a>(node: &'a Node, find: &Find, found: &mut Vec<&'a Node>) {
    if matches(node, find) {
        found.push(node);
        return;
    }
    for child in &node.children {
        collect(child, find, found);
    }
}

/// Every outermost node the description fits, in tree order.
pub(crate) fn find_all<'a>(root: &'a Node, find: &Find) -> Result<Vec<&'a Node>, HarnessError> {
    let scope = match &find.within {
        Some(key) => root
            .find(key)
            .ok_or_else(|| HarnessError::NoSuchNode(format!("key {:?} to search within", key.as_str())))?,
        None => root,
    };
    let mut found = Vec::new();
    collect(scope, find, &mut found);
    Ok(found)
}

pub(crate) fn find_one(root: &Node, find: &Find) -> Result<NodeKey, HarnessError> {
    let found = find_all(root, find)?;
    match (find.nth, found.as_slice()) {
        (Some(index), _) => found
            .get(index)
            .map(|node| node.key.clone())
            .ok_or_else(|| HarnessError::NoSuchNode(format!("{find}: there are {} matches", found.len()))),
        (None, [only]) => Ok(only.key.clone()),
        (None, []) => Err(HarnessError::NoSuchNode(find.to_string())),
        (None, several) => Err(HarnessError::Ambiguous {
            selector: find.to_string(),
            keys: several.iter().map(|node| node.key.clone()).collect(),
        }),
    }
}

impl HarnessCore {
    /// The keys of every node a description fits, in tree order; empty when none does.
    pub fn find_all(&self, find: &Find) -> Result<Vec<NodeKey>, HarnessError> {
        Ok(find_all(self.runtime.node(), find)?
            .into_iter()
            .map(|node| node.key.clone())
            .collect())
    }

    /// The node itself when it listens for events, otherwise the nearest node above it that does: a press on a
    /// label found by its text is a press on the button around it.
    pub(crate) fn listener_of(&self, key: NodeKey) -> NodeKey {
        let lineage = self.runtime.node().lineage(&key);
        lineage
            .iter()
            .rev()
            .find(|node| node.listens.interactive())
            .map_or(key, |node| node.key.clone())
    }
}
