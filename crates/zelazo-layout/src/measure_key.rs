//! What the room of a leaf depends on: its content and, for a text, the typography it is drawn in, its own or the one
//! it inherits.

use std::{
    borrow::Cow,
    hash::{Hash, Hasher},
    ops::Range,
};

use rustc_hash::FxHasher;
use taffy::NodeId;
use zelazo_ir::{Node, Primitive, TextContent, Token};

use crate::{engine::Flat, tree::Tree};

/// What the measuring of a leaf depends on, besides the style (see [`crate::Measure`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeasureKey {
    /// A node that is not measured, and the typography it gives the texts in it when it names one.
    Container(Option<u64>),
    /// A measured text: its content and typography.
    Text(u64),
    /// Anything else that is measured: only the measuring knows what it reads, so it is asked again every frame
    /// unless [`crate::Measure::answers_from_the_node`].
    Always,
}

/// The typography a text that names none takes from the nearest node above that does (decision 36).
fn inherited_typography<'a>(flat: &[Flat<'a>], index: usize) -> Option<&'a Token> {
    let mut at = flat.get(index)?.parent;
    while let Some(above) = at.and_then(|index| flat.get(index)) {
        if let Some(typography) = &above.node.style.typography {
            return Some(typography);
        }
        at = above.parent;
    }
    None
}

/// The node as it is measured: a text with the typography it inherits. A copy only where it does.
pub(crate) fn as_measured<'a>(flat: &[Flat<'a>], index: usize) -> Option<Cow<'a, Node>> {
    let node = flat.get(index)?.node;
    if !matches!(node.kind, Primitive::Text(_)) || node.style.typography.is_some() {
        return Some(Cow::Borrowed(node));
    }
    Some(match inherited_typography(flat, index) {
        Some(typography) => {
            let mut node = node.clone();
            node.style.typography = Some(typography.clone());
            Cow::Owned(node)
        }
        None => Cow::Borrowed(node),
    })
}

pub(crate) fn key_of(flat: &[Flat<'_>], index: usize, entry: &Flat<'_>) -> MeasureKey {
    match &entry.node.kind {
        Primitive::Container => {
            let given = entry.node.style.typography.as_ref();
            MeasureKey::Container(given.map(|typography| {
                let mut hasher = FxHasher::default();
                typography.hash(&mut hasher);
                hasher.finish()
            }))
        }
        Primitive::Text(content) => {
            let mut hasher = FxHasher::default();
            match content {
                TextContent::Literal(text) | TextContent::Message(text) => text.hash(&mut hasher),
                _ => "".hash(&mut hasher),
            }
            let own = entry.node.style.typography.as_ref();
            own.or_else(|| inherited_typography(flat, index)).hash(&mut hasher);
            entry
                .node
                .style
                .effects
                .text
                .map(|text| text.overflow)
                .hash(&mut hasher);
            MeasureKey::Text(hasher.finish())
        }
        _ => MeasureKey::Always,
    }
}

/// The nodes under the one at `index`.
pub(crate) fn inside(flat: &[Flat<'_>], index: usize) -> Range<usize> {
    let depth = flat.get(index).map_or(usize::MAX, |entry| entry.depth);
    let count = flat.iter().skip(index + 1).take_while(|entry| entry.depth > depth);
    index + 1..index + 1 + count.count()
}

/// The texts of `range` whose inherited typography is another one now are measured again, marked or not.
pub(crate) fn remeasure_retyped(
    flat: &[Flat<'_>],
    range: Range<usize>,
    (keys, ids): (&mut [MeasureKey], &[NodeId]),
    tree: &mut Tree,
) {
    let texts = flat.iter().zip(keys).zip(ids).enumerate();
    for (at, ((entry, kept), &id)) in texts.take(range.end).skip(range.start) {
        if !matches!(kept, MeasureKey::Text(_)) {
            continue;
        }
        let key = key_of(flat, at, entry);
        if key != *kept {
            tree.mark_dirty(id);
            *kept = key;
        }
    }
}
