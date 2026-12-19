//! Placing again, in place, the nodes of a tree of the same shape whose own inputs or whose parent's answer changed.

use std::{collections::BTreeMap, sync::Arc};

use zelazo_ir::{Marks, NodeKey};

use super::{HANDS_DOWN, Lists, REPATHED, SHIFTED, path_under};
use crate::{
    engine::{Flat, RawBox},
    place::{Context, Input, Traits, has_range, place, place_again, rect_bits, shift},
    quality::may_report,
};

/// What placing some nodes again changed besides the nodes.
pub(super) struct Touched {
    /// How many nodes were placed again.
    pub(super) count: usize,
    /// The nodes whose place or whose own fields may be others, and the parents of the latter.
    pub(super) recheck: Vec<usize>,
    /// Those of them whose place may be reported (`check_quality`).
    pub(super) requality: Vec<usize>,
    /// Per node, what its children have to know: `HANDS_DOWN`, `REPATHED`.
    pub(super) flags: Vec<u8>,
    pub(super) keys: bool,
    pub(super) order: bool,
    pub(super) scrolls: bool,
    /// Some node placed again has other traits than it had.
    pub(super) retraited: bool,
}

/// Places again, in place, the nodes of `lists` whose own inputs or whose parent's answer changed. `regrouped`
/// says a node may sit under another parent or at another place among its siblings than it did, which a tree of
/// the same shape rules out.
pub(super) fn place_touched(
    flat: &[Flat<'_>],
    boxes: &[RawBox],
    (marks, moved): (Marks<'_>, &[bool]),
    regrouped: bool,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    lists: &mut Lists<'_>,
) -> Touched {
    let count = lists.nodes.len();
    let mut touched = Touched {
        count: 0,
        recheck: Vec::new(),
        requality: Vec::new(),
        flags: vec![0_u8; count],
        keys: false,
        order: false,
        scrolls: false,
        retraited: false,
    };
    let end = count.min(flat.len()).min(boxes.len()).min(moved.len());
    // The depth of the outermost node walked whose children read its flag: outside its subtree no parent has one,
    // so the nodes whose own inputs are what they were are passed over without a look.
    let mut flagged: Option<usize> = None;
    let mut index = 0;
    while index < end {
        if flagged.is_none() && !regrouped {
            index = next_stirred(index..end, (marks, moved), lists.ranged);
            if index == end {
                break;
            }
        }
        let (Some(entry), Some(raw), Some(&own_moved)) = (flat.get(index), boxes.get(index), moved.get(index)) else {
            break;
        };
        if flagged.is_some_and(|depth| entry.depth <= depth) {
            flagged = None;
        }
        let changed = (own_moved, marks.changed(index), regrouped);
        touch(index, (entry, raw), changed, scroll, lists, &mut touched);
        if flagged.is_none() && touched.flags.get(index).is_some_and(|&flag| flag != 0) {
            flagged = Some(entry.depth);
        }
        index += 1;
    }
    touched
}

/// The first node in `range` that may have to be placed again whatever its parent did: its box moved, it is
/// marked, or it has somewhere to scroll. Without lists that cover the range, its start.
fn next_stirred(range: std::ops::Range<usize>, (marks, moved): (Marks<'_>, &[bool]), ranged: &[bool]) -> usize {
    let start = range.start;
    let (Some(moved), Some(ranged)) = (moved.get(range.clone()), ranged.get(range.clone())) else {
        return start;
    };
    let marked = match marks {
        Marks::None => moved,
        Marks::Some(marked) => match marked.get(range) {
            Some(marked) => marked,
            None => return start,
        },
        Marks::Every => return start,
    };
    start + first_set(moved, ranged, marked)
}

/// The first place where any of three lists of the same length holds `true`, or their length.
fn first_set(first: &[bool], second: &[bool], third: &[bool]) -> usize {
    const LANES: usize = 64;
    let any = |((&a, &b), &c): ((&bool, &bool), &bool)| a | b | c;
    // A node that changed tends to have changed neighbours: the next one is looked at before whole runs.
    if let (Some(&a), Some(&b), Some(&c)) = (first.first(), second.first(), third.first())
        && (a | b | c)
    {
        return 0;
    }
    let mut passed = 0;
    for ((first, second), third) in first.chunks(LANES).zip(second.chunks(LANES)).zip(third.chunks(LANES)) {
        let mut lanes = first.iter().zip(second).zip(third);
        if lanes.clone().fold(false, |found, lane| found | any(lane)) {
            return passed + lanes.position(any).unwrap_or(0);
        }
        passed += first.len();
    }
    passed
}

/// Places node `index` again if its own inputs, `(moved, marked, regrouped)`, or what its parent hands down
/// changed.
fn touch(
    index: usize,
    (entry, raw): (&Flat<'_>, &RawBox),
    (moved, marked, regrouped): (bool, bool, bool),
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    lists: &mut Lists<'_>,
    touched: &mut Touched,
) {
    let above = entry.parent.and_then(|p| touched.flags.get(p).copied()).unwrap_or(0);
    let ranged = lists.ranged.get(index).copied().unwrap_or(true);
    // Most nodes of most frames: told by what is small enough to stay in the cache.
    if !regrouped && !moved && above == 0 && !marked && !ranged {
        return;
    }
    if !regrouped && !moved && above == SHIFTED && !marked && !ranged && shift_in_place(index, entry, lists, touched) {
        return;
    }
    if marked {
        touched.recheck.push(index);
        touched.recheck.extend(entry.parent);
        touched.requality.push(index);
        touched.requality.extend(entry.parent);
    }
    let (Some(old), Some(old_traits), Some(old_context)) = (
        lists.nodes.get(index),
        lists.traits.get(index),
        lists.contexts.get(index),
    ) else {
        return;
    };
    let same_place = !regrouped
        || (old.parent == entry.parent
            && old.path.idx().last().copied()
                == entry
                    .parent
                    .map(|_| u32::try_from(entry.child_index).unwrap_or(u32::MAX)));
    let settled = !moved && above == 0 && same_place && !ranged;
    if settled && !marked {
        return;
    }
    if !marked && !regrouped && !moved && above & REPATHED == 0 {
        place_in_place(index, (entry, raw), scroll, lists, touched);
        return;
    }
    let own = Traits::of(entry.node);
    let same_key = old.key == entry.node.key;
    if settled && same_key && own == *old_traits {
        return;
    }
    let parent = entry.parent.and_then(|p| lists.nodes.get(p).zip(lists.contexts.get(p)));
    let path = if same_key && same_place && above & REPATHED == 0 {
        Arc::clone(&old.path)
    } else {
        path_under(parent.map(|(node, _)| node), entry)
    };
    let input = Input {
        index,
        entry,
        traits: own,
        raw,
        path,
        z: old.z,
    };
    let (node, context) = place(input, parent, scroll);
    let mut flag = 0;
    if !Arc::ptr_eq(&node.path, &old.path) {
        flag |= REPATHED;
    }
    let reordered = node.layer != old.layer || node.lift != old.lift || node.visible != old.visible;
    flag |= handed_down(
        reordered || node.clip.map(rect_bits) != old.clip.map(rect_bits),
        &context,
        old_context,
    );
    touched.count += 1;
    touched.recheck.push(index);
    touched.requality.push(index);
    touched.order |= reordered;
    touched.keys |= !same_key;
    touched.retraited |= own != *old_traits;
    touched.scrolls |= node.scrolls != old.scrolls || node.bars != old.bars;
    if let (Some(slot), Some(kept_traits), Some(kept_context), Some(kept_flag), Some(kept_ranged)) = (
        lists.nodes.get_mut(index),
        lists.traits.get_mut(index),
        lists.contexts.get_mut(index),
        touched.flags.get_mut(index),
        lists.ranged.get_mut(index),
    ) {
        *kept_ranged = has_range(node.max_scroll);
        *slot = node;
        *kept_traits = own;
        *kept_context = context;
        *kept_flag = flag;
    }
}

/// `place_touched` for a node that is what it was, under the same parent, with the same box.
fn place_in_place(
    index: usize,
    (entry, raw): (&Flat<'_>, &RawBox),
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    lists: &mut Lists<'_>,
    touched: &mut Touched,
) {
    let (Some((done, rest)), Some((done_contexts, rest_contexts))) = (
        lists.nodes.split_at_mut_checked(index),
        lists.contexts.split_at_mut_checked(index),
    ) else {
        return;
    };
    let (Some(slot), Some(kept_context), Some(&traits)) =
        (rest.first_mut(), rest_contexts.first_mut(), lists.traits.get(index))
    else {
        return;
    };
    let parent = entry.parent.and_then(|p| done.get(p).zip(done_contexts.get(p)));
    let (layer, visible, clip, scrolls, bars) = (
        (slot.layer, slot.lift),
        slot.visible,
        slot.clip.map(rect_bits),
        slot.scrolls,
        slot.bars,
    );
    let reported = may_report(slot);
    let context = place_again(slot, traits, raw, parent, scroll);
    let reordered = (slot.layer, slot.lift) != layer || slot.visible != visible;
    let flag = handed_down(reordered || slot.clip.map(rect_bits) != clip, &context, kept_context);
    touched.count += 1;
    touched.recheck.push(index);
    // Its box is the one it had, so the same overflow and size unless `Anchor::fit` cuts it now by another length:
    // only a node that could be reported before or now is looked at again.
    if reported || may_report(slot) {
        touched.requality.push(index);
    }
    touched.order |= reordered;
    touched.scrolls |= slot.scrolls != scrolls || slot.bars != bars;
    *kept_context = context;
    if let (Some(kept_ranged), Some(kept_flag)) = (lists.ranged.get_mut(index), touched.flags.get_mut(index)) {
        *kept_ranged = has_range(slot.max_scroll);
        *kept_flag = flag;
    }
}

/// What a node placed again tells its children, given whether its own clip, layer or visibility changed.
fn handed_down(reshaped: bool, context: &Context, before: &Context) -> u8 {
    if reshaped {
        HANDS_DOWN
    } else if context.same(before) {
        0
    } else if context.same_but_scroll(before) {
        SHIFTED
    } else {
        HANDS_DOWN
    }
}

/// `place_touched` for a node that is what it was under a parent that only scrolled; `false` when it cannot move
/// as a whole.
fn shift_in_place(index: usize, entry: &Flat<'_>, lists: &mut Lists<'_>, touched: &mut Touched) -> bool {
    let Some((done, rest)) = lists.contexts.split_at_mut_checked(index) else {
        return false;
    };
    let (Some(above), Some(context), Some(node), Some(&traits)) = (
        entry.parent.and_then(|parent| done.get(parent)),
        rest.first_mut(),
        lists.nodes.get_mut(index),
        lists.traits.get(index),
    ) else {
        return false;
    };
    let Some(same_clip) = shift(node, traits, context, above) else {
        return false;
    };
    touched.count += 1;
    touched.recheck.push(index);
    if may_report(node) {
        touched.requality.push(index);
    }
    if let Some(flag) = touched.flags.get_mut(index) {
        *flag = if same_clip { SHIFTED } else { HANDS_DOWN };
    }
    true
}
