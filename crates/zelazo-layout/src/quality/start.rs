//! Content that sticks out of the left or top edge of its box: a row justified to its end, or centered content, that is
//! larger than the box. The size of the content says nothing about it, and no scrolling reaches it.

use std::collections::{BTreeMap, BTreeSet};

use zelazo_ir::{
    Code, DataValue, Diagnostic, FURTHEST_OUT, Layer, LayoutStyle, Node, NodeMark, Overflow, Position, Primitive, Size,
};

use super::{Quality, TOLERANCE, shows_its_overflow};
use crate::{
    engine::{Flat, RawBox},
    result::NodeLayout,
};

/// Whether the box starts before the box it is in.
fn starts_outside(raw: &RawBox) -> bool {
    raw.location.x < -TOLERANCE || raw.location.y < -TOLERANCE
}

/// Keeps `starting` (the nodes that start before their parent, by index) up to the node at `index`.
pub(super) fn note(starting: &mut BTreeSet<usize>, index: usize, raw: Option<&RawBox>) {
    if raw.is_some_and(starts_outside) {
        starting.insert(index);
    } else {
        starting.remove(&index);
    }
}

/// One report for each box with such content, unless what overflows at its other end is reported already.
pub(crate) fn report_starts(
    flat: &[Flat<'_>],
    (nodes, boxes): (&[NodeLayout], &[RawBox]),
    quality: &Quality,
) -> Vec<Diagnostic> {
    let mut furthest: BTreeMap<usize, (usize, Size<f32>)> = BTreeMap::new();
    for &at in &quality.starting {
        let Some((parent, out)) = sticks_out(flat, (nodes, boxes), at) else {
            continue;
        };
        if quality.found.contains_key(&parent) {
            continue;
        }
        let reach = |out: Size<f32>| out.width.max(out.height);
        if furthest
            .get(&parent)
            .is_none_or(|(_, before)| reach(out) > reach(*before))
        {
            furthest.insert(parent, (at, out));
        }
    }
    furthest
        .into_iter()
        .filter_map(|(parent, (at, out))| Some(diagnostic(nodes.get(parent)?, nodes.get(at)?, out)))
        .collect()
}

/// The parent of the node at `at` and how far the node sticks out of it to the left and above, when it is not meant to.
fn sticks_out(flat: &[Flat<'_>], (nodes, boxes): (&[NodeLayout], &[RawBox]), at: usize) -> Option<(usize, Size<f32>)> {
    let (entry, raw, placed) = (flat.get(at)?, boxes.get(at)?, nodes.get(at)?);
    let parent = entry.parent?;
    let around = flat.get(parent)?.node;
    let node = entry.node;
    if !placed.visible
        || placed.rect.is_empty()
        || stands_out(node)
        || matches!(around.kind, Primitive::Polyline(_))
        || shows_its_overflow(around)
    {
        return None;
    }
    let (across, along) = placed_outside(&node.layout);
    let out = |start: f32, overflow: Overflow, meant: bool| {
        if start < -TOLERANCE && overflow == Overflow::Visible && !meant {
            -start
        } else {
            0.0
        }
    };
    let out = Size {
        width: out(raw.location.x, around.layout.overflow_x, across),
        height: out(raw.location.y, around.layout.overflow_y, along),
    };
    (out.width > 0.0 || out.height > 0.0).then_some((parent, out))
}

fn stands_out(node: &Node) -> bool {
    node.layer != Layer::Base
        || node.marks.contains(NodeMark::Overhangs)
        || !node.placement.is_flow()
        || node.layout.position == Position::Fixed
}

/// Whether the node asks for a place before its parent's left and top edge: a negative inset or margin.
fn placed_outside(style: &LayoutStyle) -> (bool, bool) {
    let moved = style.position == Position::Relative;
    let meant = |start: Option<f32>, end: Option<f32>, margin: f32| {
        margin < 0.0 || start.is_some_and(|start| start < 0.0) || (moved && start.is_none() && end.is_some())
    };
    let (inset, margin) = (&style.inset, &style.margin);
    (
        meant(inset.left, inset.right, margin.left),
        meant(inset.top, inset.bottom, margin.top),
    )
}

fn diagnostic(around: &NodeLayout, child: &NodeLayout, out: Size<f32>) -> Diagnostic {
    let message = format!(
        "the content of a {}x{} box starts {:.0}px to the left of it and {:.0}px above it, and the box neither clips nor scrolls; furthest out: {} ({}x{})",
        around.rect.width,
        around.rect.height,
        out.width,
        out.height,
        child.key.as_str(),
        child.rect.width,
        child.rect.height,
    );
    Diagnostic::new(Code::ContentOverflows, message)
        .at(&around.path)
        .hint(
            "give the box more room, let its content shrink or wrap, or start it at the edge (`Justify::Start`, \
             `Align::Start`) and set overflow to clip or scroll: scrolling \
             reaches what lies before the start only in a reversed row or column",
        )
        .with(FURTHEST_OUT, DataValue::Text(child.key.as_str().to_owned()))
        .with("overflow_left", DataValue::Float(f64::from(out.width)))
        .with("overflow_top", DataValue::Float(f64::from(out.height)))
}
