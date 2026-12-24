//! Placing a tree that lost or gained runs of nodes: everything before the first run is kept where it did not
//! change, and what is kept by index (keys, reported problems) is moved along instead of found again.

use std::{collections::BTreeMap, sync::Arc};

use rustc_hash::FxHashMap;
use zelazo_ir::{Marks, NodeKey, Splice};

use super::{Lists, Placed, REPATHED, index_keys, place_rest, place_touched, rank_paint_order, scrolling};
use crate::{
    engine::{Flat, RawBox},
    result::NodeLayout,
};

/// The nodes before the first run are placed again only where they changed, the ones from the run on are placed
/// anew, since each has another index and maybe another parent.
pub(super) fn place_spliced(
    flat: &[Flat<'_>],
    boxes: &[RawBox],
    (splice, moved): (&Splice, &[bool]),
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    mut placed: Placed,
) -> (Placed, usize, Option<(Vec<usize>, Vec<usize>)>) {
    let nodes = Arc::make_mut(&mut placed.nodes);
    let at = splice.at().min(nodes.len());
    let old_tail = nodes.split_off(at);
    placed.traits.truncate(at);
    placed.contexts.truncate(at);
    placed.ranged.truncate(at);
    let mut lists = Lists {
        nodes,
        traits: &mut placed.traits,
        contexts: &mut placed.contexts,
        ranged: &mut placed.ranged,
    };
    let marks = Marks::Some(&splice.changed);
    let touched = place_touched(flat, boxes, (marks, moved), true, scroll, &mut lists);
    let mut kept_path: Vec<bool> = touched.flags.iter().map(|flag| flag & REPATHED == 0).collect();
    let old = |index: usize| {
        let before = splice.before(index)?;
        let old = old_tail.get(before.checked_sub(at)?)?;
        Some((old, old.parent.and_then(|parent| splice.after(parent))))
    };
    place_rest(flat, boxes, scroll, &mut lists, &mut kept_path, old);
    placed.paint_order = Arc::new(rank_paint_order(nodes));
    if touched.keys {
        placed.by_key = Arc::new(index_keys(nodes));
    } else {
        rekey(
            Arc::make_mut(&mut placed.by_key),
            &old_tail,
            nodes.get(at..).unwrap_or_default(),
        );
    }
    placed.scrolling = Arc::new(scrolling(nodes));
    drop(placed.quality.found.split_off(&at));
    drop(placed.quality.starting.split_off(&at));
    placed.quality.reaches.clear();
    let tail = at..flat.len();
    let mut recheck = touched.recheck;
    recheck.extend(tail.clone());
    let mut requality = touched.requality;
    requality.extend(tail);
    (
        placed,
        touched.count + flat.len().saturating_sub(at),
        Some((recheck, requality)),
    )
}

/// `by_key` of the kept nodes before the runs, brought to the new tail: a key answers the first node that has it.
fn rekey(by_key: &mut FxHashMap<NodeKey, usize>, old_tail: &[NodeLayout], tail: &[NodeLayout]) {
    for old in old_tail {
        if by_key.get(&old.key) == Some(&old.index) {
            by_key.remove(&old.key);
        }
    }
    for node in tail {
        by_key.entry(node.key.clone()).or_insert(node.index);
    }
}
