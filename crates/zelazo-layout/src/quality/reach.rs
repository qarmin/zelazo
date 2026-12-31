//! Which descendant of a box reaches furthest beyond it, kept from frame to frame: a box over a large page has
//! thousands of descendants, and a frame that places a few of them again only weighs those.

use std::collections::BTreeMap;

use zelazo_ir::{Layer, Node, Overflow};

use crate::{engine::Flat, geometry::Rect, place::Traits, result::NodeLayout};

/// The ways a box lets its content out: what it clips or scrolls does not overflow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Open {
    pub(super) across: bool,
    pub(super) down: bool,
}

impl Open {
    pub(super) fn of(node: &Node) -> Self {
        Self {
            across: node.layout.overflow_x == Overflow::Visible,
            down: node.layout.overflow_y == Overflow::Visible,
        }
    }

    /// How far a corner at `right` and `bottom` is beyond that of `outer`, by the ways that are open.
    fn reach(self, right: f32, bottom: f32, outer: Rect) -> f32 {
        let across = if self.across { right - outer.right() } else { f32::MIN };
        let down = if self.down { bottom - outer.bottom() } else { f32::MIN };
        across.max(down)
    }
}

/// What makes a box overflow: its visible descendant in the base layer that reaches furthest beyond its right
/// edge, or else its bottom edge, where that is `open` (by index, with how far), and one meant to stand out (in a higher layer, or one
/// that overhangs) that reaches beyond it, if any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reach {
    outer: Rect,
    open: Open,
    pub(crate) base: Option<(usize, f32)>,
    pub(crate) lifted: Option<usize>,
}

/// What one descendant adds to the `Reach` of a box.
struct Weight {
    base: Option<f32>,
    lifts: bool,
}

impl Weight {
    const NONE: Self = Self {
        base: None,
        lifts: false,
    };
}

fn weigh(node: &NodeLayout, own: Traits, overhung: bool, (outer, open): (Rect, Open)) -> Weight {
    if !node.visible {
        return Weight::NONE;
    }
    let (right, bottom) = (node.rect.right(), node.rect.bottom());
    let reach = open.reach(right, bottom, outer);
    let lifts = own.shows_overflow()
        && open.reach(
            right + node.max_scroll.width as f32,
            bottom + node.max_scroll.height as f32,
            outer,
        ) > 0.5;
    if node.layer != Layer::Base || overhung {
        Weight {
            base: None,
            lifts: lifts || reach > 0.5,
        }
    } else {
        Weight {
            base: Some(reach),
            lifts,
        }
    }
}

/// Of two descendants that reach as far, the later one in tree order.
fn beats(reach: f32, at: usize, best: Option<(usize, f32)>) -> bool {
    best.is_none_or(|(index, furthest)| reach > furthest || (at > index && reach >= furthest))
}

/// Descendants follow a node in `flat` while they are deeper. What it needs of each is in `traits`: their nodes
/// are no longer in the cache.
pub(crate) fn furthest_out(flat: &[Flat<'_>], (nodes, traits): (&[NodeLayout], &[Traits]), index: usize) -> Reach {
    let (Some((depth, open)), Some(outer)) = (
        flat.get(index).map(|entry| (entry.depth, Open::of(entry.node))),
        nodes.get(index).map(|node| node.rect),
    ) else {
        return Reach {
            outer: Rect::default(),
            open: Open {
                across: true,
                down: true,
            },
            base: None,
            lifted: None,
        };
    };
    let mut reach = Reach {
        outer,
        open,
        base: None,
        lifted: None,
    };
    // What stands in a node that overhangs stands out with it.
    let mut overhang: Option<usize> = None;
    // Under a box that clips either axis: layout counts that box in the size of what holds it, never what is in it.
    let mut cut: Option<usize> = None;
    let descendants = flat
        .iter()
        .zip(nodes)
        .enumerate()
        .skip(index + 1)
        .take_while(|(_, (entry, _))| entry.depth > depth);
    for (at, (entry, node)) in descendants {
        if cut.is_some_and(|above| entry.depth > above) {
            continue;
        }
        cut = None;
        let own = traits.get(at).copied().unwrap_or_else(|| Traits::of(entry.node));
        if overhang.is_some_and(|above| entry.depth <= above) {
            overhang = None;
        }
        if overhang.is_none() && own.overhangs() {
            overhang = Some(entry.depth);
        }
        if own.clips() {
            cut = Some(entry.depth);
        }
        let weight = weigh(node, own, overhang.is_some(), (outer, open));
        if weight.lifts && reach.lifted.is_none() {
            reach.lifted = Some(at);
        }
        if let Some(furthest) = weight.base
            && reach.base.is_none_or(|(_, before)| furthest >= before)
        {
            reach.base = Some((at, furthest));
        }
    }
    reach
}

/// How a node at `at` stands under the box at `index`: `None` when it is not in it, `Some(None)` when a box
/// between them clips it away, else whether it or a box between them overhangs.
fn under(flat: &[Flat<'_>], traits: &[Traits], index: usize, at: usize) -> Option<Option<bool>> {
    let own = |at: usize| {
        traits
            .get(at)
            .copied()
            .or_else(|| flat.get(at).map(|entry| Traits::of(entry.node)))
    };
    let mut overhung = own(at)?.overhangs();
    let mut cut = false;
    let mut above = flat.get(at)?.parent?;
    while above > index {
        let traits = own(above)?;
        overhung |= traits.overhangs();
        cut |= traits.clips();
        above = flat.get(above)?.parent?;
    }
    (above == index).then_some((!cut).then_some(overhung))
}

/// `reach` after the nodes at `changed` (sorted, each once) were placed again in a tree of the same shape whose
/// traits did not change; `None` when it has to be found again.
fn follow(
    reach: Reach,
    flat: &[Flat<'_>],
    (nodes, traits): (&[NodeLayout], &[Traits]),
    index: usize,
    changed: &[usize],
) -> Option<Reach> {
    let outer = nodes.get(index)?.rect;
    let open = Open::of(flat.get(index)?.node);
    if outer != reach.outer || open != reach.open {
        return None;
    }
    let mut best = reach.base;
    let mut lifter = reach.lifted;
    let mut lost_lifter = false;
    let from = changed.partition_point(|&at| at <= index);
    for &at in changed.get(from..).unwrap_or_default() {
        let Some(place) = under(flat, traits, index, at) else {
            // The descendants of a node are the run of nodes right after it.
            break;
        };
        let weight = match place {
            Some(overhung) => weigh(nodes.get(at)?, traits.get(at).copied()?, overhung, (outer, open)),
            None => Weight::NONE,
        };
        if reach.lifted == Some(at) && !weight.lifts {
            lost_lifter = true;
            lifter = None;
        }
        if weight.lifts && lifter.is_none() {
            lifter = Some(at);
        }
        let was_culprit = reach.base.is_some_and(|(culprit, _)| culprit == at);
        match weight.base {
            Some(furthest) if !furthest.is_finite() => return None,
            Some(furthest) if was_culprit => {
                // Nothing that did not move reached further than it did.
                let (_, before) = reach.base?;
                if furthest < before {
                    return None;
                }
                if best.is_some_and(|(culprit, _)| culprit == at) || beats(furthest, at, best) {
                    best = Some((at, furthest));
                }
            }
            Some(furthest) => {
                if beats(furthest, at, best) {
                    best = Some((at, furthest));
                }
            }
            None if was_culprit => return None,
            None => {}
        }
    }
    if lost_lifter && lifter.is_none() {
        return None;
    }
    Some(Reach {
        outer,
        open,
        base: best,
        lifted: lifter,
    })
}

/// Brings every kept `Reach` to this frame; the ones that cannot be followed are dropped, to be found again when
/// their box is looked at.
pub(crate) fn follow_all(
    reaches: &mut BTreeMap<usize, Reach>,
    flat: &[Flat<'_>],
    lists: (&[NodeLayout], &[Traits]),
    changed: &[usize],
) {
    if changed.is_empty() {
        return;
    }
    reaches.retain(|&index, reach| match follow(*reach, flat, lists, index, changed) {
        Some(followed) => {
            *reach = followed;
            true
        }
        None => false,
    });
}
