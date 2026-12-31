//! What is wrong with where a node was placed: content that overflows its box, media with no size.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use zelazo_ir::{Code, DataValue, Diagnostic, FURTHEST_OUT, Layer, Node, Primitive, Size, TextOverflow};

use crate::{
    engine::{Flat, RawBox},
    place::Traits,
    result::NodeLayout,
};

mod reach;
mod start;

use reach::{Open, furthest_out};
pub(crate) use reach::{Reach, follow_all};
pub(crate) use start::report_starts;

/// What is wrong with the place of a node, by its index, with what overflowing boxes found under them.
#[derive(Default)]
pub(crate) struct Quality {
    pub(crate) found: BTreeMap<usize, Vec<Diagnostic>>,
    pub(crate) reaches: BTreeMap<usize, Reach>,
    /// The nodes that start before the left or top edge of the box they are in.
    pub(crate) starting: BTreeSet<usize>,
}

/// Looks again at the place of the nodes at `indices`; what is wrong with the others stays in `quality`.
pub(crate) fn check_quality(
    flat: &[Flat<'_>],
    (nodes, traits, boxes): (&[NodeLayout], &[Traits], &[RawBox]),
    indices: impl Iterator<Item = usize>,
    quality: &mut Quality,
) {
    for index in indices {
        start::note(&mut quality.starting, index, boxes.get(index));
        let mut found = Vec::new();
        let mut weighed = None;
        if let Some((entry, node)) = flat.get(index).zip(nodes.get(index)).filter(|(_, node)| node.visible) {
            let kept = quality.reaches.get(&index).copied();
            let culprit = || {
                let reach = kept.unwrap_or_else(|| furthest_out(flat, (nodes, traits), index));
                weighed = Some(reach);
                reach
            };
            report_overflow(entry.node, (node, nodes), culprit, &mut found);
            report_zero_sized_media(entry.node, node, &mut found);
        }
        match weighed {
            Some(reach) => quality.reaches.insert(index, reach),
            None => quality.reaches.remove(&index),
        };
        if found.is_empty() {
            quality.found.remove(&index);
        } else {
            quality.found.insert(index, found);
        }
    }
}

/// How far content may reach beyond its box before it overflows: a line through the edge of its box reaches half
/// its width beyond it.
const TOLERANCE: f32 = 0.5;
/// No more than this is lost or gained by rounding the edges of a box.
const ROUNDED_AWAY: f32 = 1.0;

/// Whether the place of `node` can be reported at all: content beyond its box, or no size. A node for which this is
/// false had nothing reported before and has nothing now, whatever moved it.
pub(crate) fn may_report(node: &NodeLayout) -> bool {
    node.max_scroll.width > f64::from(TOLERANCE)
        || node.max_scroll.height > f64::from(TOLERANCE)
        || node.rect.is_empty()
}

fn report_overflow(
    source: &Node,
    (node, nodes): (&NodeLayout, &[NodeLayout]),
    culprit: impl FnOnce() -> Reach,
    found: &mut Vec<Diagnostic>,
) {
    // A popup child (a higher layer) is meant to stand out of its parent, the way it escapes the parent's clip.
    let open = Open::of(source);
    let out = Size {
        width: if open.across { node.max_scroll.width as f32 } else { 0.0 },
        height: if open.down { node.max_scroll.height as f32 } else { 0.0 },
    };
    if out.width <= TOLERANCE && out.height <= TOLERANCE {
        return;
    }
    if matches!(source.kind, Primitive::Polyline(_))
        || shows_its_overflow(source)
        || source.children.iter().any(|child| child.layer != Layer::Base)
    {
        return;
    }
    let outermost = culprit();
    let culprit = outermost
        .base
        .filter(|(_, reach)| *reach > 0.5)
        .and_then(|(at, reach)| Some((nodes.get(at)?, reach)));
    // A popup deeper down (a tumbler's wheel) and a node that overhangs stand out the same way; they only count
    // when nothing else does. Content that reached out only where it was before layout moved it (a menu opened near
    // an edge, a list turned over its trigger) reaches nowhere now.
    if culprit.is_none() && (outermost.lifted.is_some() || moved_after_flow(source)) {
        return;
    }
    let is_text = |node: &Node| matches!(node.kind, Primitive::Text(_));
    // Sizes are fractions and boxes are drawn on whole units: a child as wide as its parent is drawn fits it.
    if culprit.is_none() && !is_text(source) && out.width <= ROUNDED_AWAY && out.height <= ROUNDED_AWAY {
        return;
    }
    let mut message = format!(
        "the content of a {}x{} box extends {:.0}px to the right and {:.0}px below it, and the box neither clips nor scrolls",
        node.rect.width, node.rect.height, out.width, out.height
    );
    if let Some((child, reach)) = culprit {
        let _ = write!(
            message,
            "; furthest out: {} ({}x{} at {},{}, {reach:.0}px past the edge)",
            child.key.as_str(),
            child.rect.width,
            child.rect.height,
            child.rect.x,
            child.rect.y
        );
    }
    let diagnostic = Diagnostic::new(Code::ContentOverflows, message);
    let diagnostic = match culprit {
        Some((child, _)) => diagnostic.with(FURTHEST_OUT, DataValue::Text(child.key.as_str().to_owned())),
        None => diagnostic,
    };
    let text_reaches_out = culprit
        .and_then(|(child, _)| source.find(&child.key))
        .map_or_else(|| source.children.iter().any(is_text), is_text);
    let hint = if text_reaches_out {
        "set overflow to clip or scroll, give the box more room, or keep the text on one line with `Element::ellipsis()` \
         (`TextOverflow::Ellipsis` or `Clip`)"
    } else {
        "set overflow to clip or scroll, give the box more room, or let it shrink"
    };
    found.push(
        diagnostic
            .at(&node.path)
            .hint(hint)
            .with("overflow_x", DataValue::Float(f64::from(out.width)))
            .with("overflow_y", DataValue::Float(f64::from(out.height))),
    );
}

fn moved_after_flow(source: &Node) -> bool {
    let mut stack: Vec<&Node> = source.children.iter().collect();
    while let Some(node) = stack.pop() {
        if !node.placement.is_flow() {
            return true;
        }
        stack.extend(node.children.iter());
    }
    false
}

/// A text node whose lines are meant to be drawn past its box (`TextOverflow::Visible`), as a popup stands out.
pub(crate) fn shows_its_overflow(source: &Node) -> bool {
    matches!(source.kind, Primitive::Text(_))
        && source
            .style
            .effects
            .text
            .is_some_and(|text| text.overflow == TextOverflow::Visible)
}

fn report_zero_sized_media(source: &Node, node: &NodeLayout, found: &mut Vec<Diagnostic>) {
    // The source is read last: most nodes have a size, and reading every touched node's source costs a cache miss.
    let is_media = || {
        matches!(
            source.kind,
            Primitive::Image(_) | Primitive::Video(_) | Primitive::Canvas(_)
        )
    };
    if node.rect.is_empty() && is_media() {
        let message = format!(
            "a media node is {}x{} and cannot be seen",
            node.rect.width, node.rect.height
        );
        found.push(
            Diagnostic::new(Code::ZeroSizedMedia, message)
                .at(&node.path)
                .hint("give it a size, or let it grow inside a flex container"),
        );
    }
}
