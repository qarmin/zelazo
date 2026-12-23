//! Places the solved boxes in the window: absolute rectangles, clips, layers and the paint order. The result is kept,
//! so a frame of the same shape places again only the nodes whose own inputs or whose parent's answer changed.

use std::{collections::BTreeMap, sync::Arc};

use rustc_hash::FxHashMap;
use zelazo_ir::{Diagnostics, Layer, Marks, NodeKey, NodePath, Splice};

use crate::{
    engine::{Flat, RawBox},
    place::{Context, Input, Traits, has_range, place},
    quality::{Quality, check_quality, follow_all, report_starts},
    result::{Layout, LayoutStats, NodeLayout},
};

mod spliced;
mod touched;

use spliced::place_spliced;
use touched::place_touched;

/// The last frame's placing, shared with the `Layout` it was returned in.
pub(crate) struct Placed {
    nodes: Arc<Vec<NodeLayout>>,
    paint_order: Arc<Vec<usize>>,
    by_key: Arc<FxHashMap<NodeKey, usize>>,
    /// The nodes that scroll on some axis, in tree order.
    scrolling: Arc<Vec<usize>>,
    traits: Vec<Traits>,
    contexts: Vec<Context>,
    /// Per node, whether it has somewhere to scroll: such a node is placed in every frame.
    ranged: Vec<bool>,
    quality: Quality,
    /// The nodes the last frame looked at: every other one has the place it had. `None` when it placed them all.
    pub(crate) again: Option<Vec<usize>>,
}

/// The children of the node read something that changed.
const HANDS_DOWN: u8 = 1;
const REPATHED: u8 = 2;
/// The children of the node read only another scroll offset: they move with it and keep the rest.
const SHIFTED: u8 = 4;

fn path_under(parent: Option<&NodeLayout>, entry: &Flat<'_>) -> Arc<NodePath> {
    Arc::new(match parent {
        Some(parent) => parent.path.child(entry.node.key.clone(), entry.child_index),
        None => NodePath::root(&entry.node.key),
    })
}

/// What of the last frame's placing is still good.
pub(crate) enum Reuse<'a> {
    /// Only the paths of nodes that stayed where they were.
    Nothing,
    /// The tree has the shape it had, and these nodes of it may differ.
    Same(Marks<'a>),
    /// A run of nodes was replaced: what comes before it is placed as in a tree of the same shape, the rest again.
    Spliced(&'a Splice),
}

/// Places every node; `moved` says which solved `boxes` differ from the last frame's.
pub(crate) fn assemble(
    flat: &[Flat<'_>],
    (boxes, moved): (&[RawBox], &[bool]),
    reuse: Reuse<'_>,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    kept: &mut Option<Placed>,
    mut stats: LayoutStats,
    mut diagnostics: Diagnostics,
) -> Layout {
    let same_size = |placed: &Placed, count: usize| placed.nodes.len() == count && placed.traits.len() == count;
    let solved = moved.len() == flat.len();
    let (mut placed, again, recheck) = match (kept.take(), reuse) {
        (Some(placed), Reuse::Same(marks)) if solved && same_size(&placed, flat.len()) => {
            place_changed(flat, boxes, (marks, moved), scroll, placed)
        }
        (Some(placed), Reuse::Spliced(splice))
            if solved && same_size(&placed, flat.len() + splice.removed() - splice.inserted()) =>
        {
            place_spliced(flat, boxes, (splice, moved), scroll, placed)
        }
        (previous, _) => (place_all(flat, boxes, scroll, previous.as_ref()), flat.len(), None),
    };
    stats.placed = again;
    if let Some((_, quality)) = &recheck {
        check_quality(
            flat,
            (&placed.nodes, &placed.traits, boxes),
            quality.iter().copied(),
            &mut placed.quality,
        );
    } else {
        placed.quality = Quality::default();
        check_quality(
            flat,
            (&placed.nodes, &placed.traits, boxes),
            0..flat.len(),
            &mut placed.quality,
        );
    }
    placed.again = recheck.map(|(moved, _)| moved);
    for found in placed.quality.found.values().flatten() {
        diagnostics.push(found.clone());
    }
    for found in report_starts(flat, (&placed.nodes, boxes), &placed.quality) {
        diagnostics.push(found);
    }
    let layout = Layout::new(
        Arc::clone(&placed.nodes),
        Arc::clone(&placed.paint_order),
        Arc::clone(&placed.by_key),
        Arc::clone(&placed.scrolling),
        stats,
        diagnostics,
    );
    *kept = Some(placed);
    layout
}

/// The placed nodes with what each hands down, growing as the tree is walked.
struct Lists<'a> {
    nodes: &'a mut Vec<NodeLayout>,
    traits: &'a mut Vec<Traits>,
    contexts: &'a mut Vec<Context>,
    ranged: &'a mut Vec<bool>,
}

/// Places the nodes from `lists.nodes.len()` on. `old` gives the node a place had before with where its parent is
/// now, and `kept_path` says for every node placed so far whether it has the path it had: a node keeps its path
/// when it, its parent and its place among the parent's children are what they were.
fn place_rest<'o>(
    flat: &[Flat<'_>],
    boxes: &[RawBox],
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    lists: &mut Lists<'_>,
    kept_path: &mut Vec<bool>,
    old: impl Fn(usize) -> Option<(&'o NodeLayout, Option<usize>)>,
) {
    let from = lists.nodes.len();
    kept_path.resize(flat.len(), false);
    for ((index, entry), raw) in flat.iter().enumerate().zip(boxes).skip(from) {
        let parent = entry.parent.and_then(|p| lists.nodes.get(p).zip(lists.contexts.get(p)));
        let parent_kept = entry.parent.is_none_or(|p| kept_path.get(p).copied().unwrap_or(false));
        let old_path = old(index)
            .filter(|(old, parent_now)| parent_kept && *parent_now == entry.parent && old.key == entry.node.key)
            .filter(|(old, _)| {
                old.path.idx().last().copied()
                    == entry
                        .parent
                        .map(|_| u32::try_from(entry.child_index).unwrap_or(u32::MAX))
            })
            .map(|(old, _)| Arc::clone(&old.path));
        if let (Some(_), Some(slot)) = (&old_path, kept_path.get_mut(index)) {
            *slot = true;
        }
        let path = old_path.unwrap_or_else(|| path_under(parent.map(|(node, _)| node), entry));
        let own = Traits::of(entry.node);
        let input = Input {
            index,
            entry,
            traits: own,
            raw,
            path,
            z: 0,
        };
        let (node, context) = place(input, parent, scroll);
        lists.ranged.push(has_range(node.max_scroll));
        lists.nodes.push(node);
        lists.traits.push(own);
        lists.contexts.push(context);
    }
}

fn place_all(
    flat: &[Flat<'_>],
    boxes: &[RawBox],
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    previous: Option<&Placed>,
) -> Placed {
    let mut nodes: Vec<NodeLayout> = Vec::with_capacity(flat.len());
    let mut traits: Vec<Traits> = Vec::with_capacity(flat.len());
    let mut contexts: Vec<Context> = Vec::with_capacity(flat.len());
    let mut ranged: Vec<bool> = Vec::with_capacity(flat.len());
    let mut lists = Lists {
        nodes: &mut nodes,
        traits: &mut traits,
        contexts: &mut contexts,
        ranged: &mut ranged,
    };
    let old = |index: usize| {
        let old = previous.and_then(|previous| previous.nodes.get(index))?;
        Some((old, old.parent))
    };
    place_rest(flat, boxes, scroll, &mut lists, &mut Vec::new(), old);
    let paint_order = rank_paint_order(&mut nodes);
    let by_key = index_keys(&nodes);
    Placed {
        scrolling: Arc::new(scrolling(&nodes)),
        nodes: Arc::new(nodes),
        paint_order: Arc::new(paint_order),
        by_key: Arc::new(by_key),
        traits,
        contexts,
        ranged,
        quality: Quality::default(),
        again: None,
    }
}

fn place_changed(
    flat: &[Flat<'_>],
    boxes: &[RawBox],
    changed: (Marks<'_>, &[bool]),
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    mut placed: Placed,
) -> (Placed, usize, Option<(Vec<usize>, Vec<usize>)>) {
    // In place when the caller let go of the last frame's layout, else on a copy.
    let nodes = Arc::make_mut(&mut placed.nodes);
    let mut lists = Lists {
        nodes,
        traits: &mut placed.traits,
        contexts: &mut placed.contexts,
        ranged: &mut placed.ranged,
    };
    let touched = place_touched(flat, boxes, changed, false, scroll, &mut lists);
    if touched.order {
        placed.paint_order = Arc::new(rank_paint_order(nodes));
    }
    if touched.keys {
        placed.by_key = Arc::new(index_keys(nodes));
    }
    if touched.scrolls {
        placed.scrolling = Arc::new(scrolling(nodes));
    }
    // Weighing a node again walks up to the box: past a fraction of the tree, looking at all of it is cheaper.
    if touched.order || touched.retraited || touched.recheck.len() > nodes.len() / 8 {
        placed.quality.reaches.clear();
    } else if !placed.quality.reaches.is_empty() {
        let mut changed = touched.recheck.clone();
        changed.sort_unstable();
        changed.dedup();
        follow_all(&mut placed.quality.reaches, flat, (nodes, &placed.traits), &changed);
    }
    (placed, touched.count, Some((touched.recheck, touched.requality)))
}

fn scrolling(nodes: &[NodeLayout]) -> Vec<usize> {
    nodes
        .iter()
        .filter(|node| node.scrolls.width || node.scrolls.height)
        .map(|node| node.index)
        .collect()
}

fn index_keys(nodes: &[NodeLayout]) -> FxHashMap<NodeKey, usize> {
    let mut by_key = FxHashMap::with_capacity_and_hasher(nodes.len(), Default::default());
    for node in nodes {
        by_key.entry(node.key.clone()).or_insert(node.index);
    }
    by_key
}

/// Visible nodes sorted by layer, then by how much they float within it, then document order; the rank is stored as `z`, zero for the hidden ones.
fn rank_paint_order(nodes: &mut [NodeLayout]) -> Vec<usize> {
    let mut order: Vec<(Layer, u8, usize)> = nodes
        .iter()
        .filter(|node| node.visible)
        .map(|node| (node.layer, node.lift, node.index))
        .collect();
    order.sort();
    for node in nodes.iter_mut() {
        node.z = 0;
    }
    for (rank, &(_, _, index)) in order.iter().enumerate() {
        if let Some(node) = nodes.get_mut(index) {
            node.z = rank + 1;
        }
    }
    order.into_iter().map(|(_, _, index)| index).collect()
}
