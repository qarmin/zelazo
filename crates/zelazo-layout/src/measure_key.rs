//! What the room of a leaf depends on: its content and, for a text, the typography and the direction it is drawn in, its
//! own or those it inherits.

use std::{
    hash::{Hash, Hasher},
    ops::Range,
};

use rustc_hash::FxHasher;
use taffy::NodeId;
use zelazo_ir::{LayoutStyle, Node, Primitive, TextContent, Token, WritingDirection};

use crate::{convert::across, engine::Flat, tree::Tree};

/// What the measuring of a leaf depends on, besides the style (see [`crate::Measure`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeasureKey {
    /// A node that is not measured, and the typography and direction it gives the texts in it when it names one.
    Container(Option<u64>),
    /// A measured text: its content, typography and direction.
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

/// The direction a text is painted in when its own placement does not say it (`zelazo_scene` finds the same).
fn given_direction(entry: &Flat<'_>) -> Option<WritingDirection> {
    let effects = &entry.node.style.effects;
    match effects.text.and_then(|text| text.direction) {
        Some(_) => None,
        None => (effects.direction).or(entry.under_rtl.then_some(WritingDirection::Rtl)),
    }
}

/// A text with the typography and the right-to-left direction it inherits as its own, as it is measured; `None` for a
/// node that is measured as it stands.
pub(crate) fn as_measured(flat: &[Flat<'_>], index: usize, entry: &Flat<'_>) -> Option<Node> {
    if !matches!(entry.node.kind, Primitive::Text(_)) {
        return None;
    }
    let typography = match entry.node.style.typography {
        Some(_) => None,
        None => inherited_typography(flat, index),
    };
    let direction = given_direction(entry).filter(|&direction| direction == WritingDirection::Rtl);
    if typography.is_none() && direction.is_none() {
        return None;
    }
    let mut node = entry.node.clone();
    if typography.is_some() {
        node.style.typography = typography.cloned();
    }
    if direction.is_some() {
        node.style.effects.text.get_or_insert_default().direction = direction;
    }
    Some(node)
}

pub(crate) fn key_of(flat: &[Flat<'_>], index: usize, entry: &Flat<'_>) -> MeasureKey {
    match &entry.node.kind {
        Primitive::Container => {
            let style = &entry.node.style;
            let given = (style.typography.as_ref(), style.effects.direction);
            MeasureKey::Container((given != (None, None)).then(|| {
                let mut hasher = FxHasher::default();
                given.hash(&mut hasher);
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
            let placement = entry.node.style.effects.text;
            placement.map(|text| text.overflow).hash(&mut hasher);
            let direction = placement
                .and_then(|text| text.direction)
                .or_else(|| given_direction(entry));
            (direction == Some(WritingDirection::Rtl)).hash(&mut hasher);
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

/// A kept column starts its children at the other side when the area it is in turned round.
pub(crate) fn turn(entry: &Flat<'_>, id: NodeId, tree: &mut Tree) {
    let layout = &entry.node.layout;
    let from_right = entry.runs_from_right();
    let wanted = if layout.is_finite() {
        across(layout, from_right)
    } else {
        across(&LayoutStyle::default(), from_right)
    };
    let kept = tree.style(id);
    if kept.direction != wanted {
        let style = taffy::Style {
            direction: wanted,
            ..kept.clone()
        };
        tree.set_style(id, style);
    }
}

/// The texts of `range` whose inherited typography or direction is another one now are measured again, marked or not,
/// and its columns start where they do now.
pub(crate) fn remeasure_inheriting(
    flat: &[Flat<'_>],
    range: Range<usize>,
    (keys, ids): (&mut [MeasureKey], &[NodeId]),
    tree: &mut Tree,
) {
    let texts = flat.iter().zip(keys).zip(ids).enumerate();
    for (at, ((entry, kept), &id)) in texts.take(range.end).skip(range.start) {
        if !matches!(kept, MeasureKey::Text(_)) {
            turn(entry, id, tree);
            continue;
        }
        let key = key_of(flat, at, entry);
        if key != *kept {
            tree.mark_dirty(id);
            *kept = key;
        }
    }
}
