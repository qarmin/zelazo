//! The keys of a finished subtree moved into a scope (`ViewCx::scoped`).

use zelazo_ir::{Node, NodeKey};

use super::Element;
use crate::memo::MemoMark;

fn enter(key: &mut NodeKey, scope: &str) {
    if !key.as_bytes().starts_with(scope.as_bytes()) {
        *key = NodeKey::joined(scope, key.as_str());
    }
}

/// `kept` are the remembered subtrees under `node`, which is `depth` steps down, in the order of the tree.
fn enter_node(node: &mut Node, scope: &str, kept: &[&MemoMark], depth: usize) {
    if kept.first().is_some_and(|mark| mark.path.len() == depth) {
        return;
    }
    enter(&mut node.key, scope);
    if let Some(ties) = &mut node.ties {
        for tied in [&mut ties.forward_focus, &mut ties.owner, &mut ties.scrolls_with]
            .into_iter()
            .flatten()
        {
            enter(tied, scope);
        }
    }
    let mut rest = kept;
    for (index, child) in node.children.iter_mut().enumerate() {
        let under = rest
            .iter()
            .take_while(|mark| {
                let step = mark.path.iter().rev().nth(depth);
                step.is_some_and(|step| usize::try_from(*step) == Ok(index))
            })
            .count();
        let (inside, after) = rest.split_at(under);
        rest = after;
        enter_node(child, scope, inside, depth + 1);
    }
}

impl<Msg> Element<Msg> {
    /// Puts `scope` before every key that does not have it yet. The remembered subtrees are passed by: `ViewCx::memo`
    /// keeps them with the keys of the scope they were built in, and going through them would cost what it saves.
    pub(crate) fn enter_scope(&mut self, scope: &str) {
        let kept: Vec<&MemoMark> = self.descendants.memos.iter().map(|(mark, _)| mark).collect();
        enter_node(&mut self.node, scope, &kept, 0);
        for (key, ..) in &mut self.descendants.handlers {
            enter(key, scope);
        }
        for (key, _) in &mut self.descendants.scroll_requests {
            enter(key, scope);
        }
    }
}
