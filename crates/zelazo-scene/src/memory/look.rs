//! Which nodes a frame has to paint again, and painting them into the kept commands.

use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

use rustc_hash::FxHasher;
use zelazo_ir::{Diagnostics, FocusRing, Interaction, Marks, Node, NodeKey, Shown, set_indices};
use zelazo_layout::NodeLayout;
use zelazo_theme::Motion;

use super::{Frame, Kept, Placement};
use crate::{
    builder::Painter,
    fade::fade_under,
    op::{Command, Part},
};

/// Per node, where the nodes under it end in tree order.
pub(super) fn subtree_ends(nodes: &[NodeLayout]) -> Vec<usize> {
    let mut ends: Vec<usize> = (1..=nodes.len()).collect();
    for (index, node) in nodes.iter().enumerate().rev() {
        let end = ends.get(index).copied().unwrap_or(index + 1);
        if let Some(above) = node.parent.and_then(|parent| ends.get_mut(parent)) {
            *above = (*above).max(end);
        }
    }
    ends
}

/// What the parts of a control read of the node they belong to, when `source` is such a node (see
/// `builder::owner`): which node it is, whether it is disabled and how it is shown. Never 0.
fn owner_mark(source: &Node, placed: &NodeLayout) -> Option<u64> {
    let shown = source.style.effects.shown;
    if !source.listens.interactive() && shown.is_none() {
        return None;
    }
    let mut hasher = FxHasher::default();
    placed.key.hash(&mut hasher);
    (source.state.disabled, shown.map(Shown::bits)).hash(&mut hasher);
    Some(hasher.finish() | 1)
}

impl Frame<'_> {
    /// In tree order, so a node knows whether what it inherits changed: which nodes have to be painted again.
    /// `named` are the nodes whose place may be another: with them, only they, the marked ones, the
    /// `restless` ones and what is under a node that hands down something else are looked at.
    pub(super) fn find_changed(&mut self, kept: &mut Kept, marks: Marks<'_>, named: Option<&[usize]>) {
        let count = self.sources.len();
        let mut handed = vec![false; count];
        let Some(named) = named else {
            for index in 0..count {
                self.look_at(kept, marks, &mut handed, index);
            }
            kept.ends = subtree_ends(self.layout.nodes());
            self.find_scrollers();
            return;
        };
        let mut wanted: Vec<usize> = named.to_vec();
        if let Marks::Some(changed) = marks {
            wanted.extend(set_indices(changed));
        }
        wanted.extend(set_indices(&kept.restless));
        wanted.sort_unstable();
        wanted.dedup();
        let mut wanted = wanted.into_iter().peekable();
        // Everything under a node that hands down something else, up to here.
        let mut under = 0;
        let mut index = 0;
        while index < count {
            if index >= under {
                while wanted.next_if(|&next| next < index).is_some() {}
                match wanted.peek() {
                    Some(&next) => index = next,
                    None => break,
                }
            }
            if self.look_at(kept, marks, &mut handed, index) {
                under = under.max(kept.ends.get(index).copied().unwrap_or(count));
            }
            index += 1;
        }
        self.find_scrollers();
    }

    /// Visible nodes that show a scroll bar, in tree order.
    fn find_scrollers(&mut self) {
        let shows = |node: &&NodeLayout| node.visible && node.shows_scroll_bar();
        self.scrollers = self.layout.scrolling().filter(shows).map(|node| node.index).collect();
    }

    /// Decides whether the node at `index` is painted again; `true` when its children inherit something else.
    fn look_at(&mut self, kept: &mut Kept, marks: Marks<'_>, handed: &mut [bool], index: usize) -> bool {
        let (Some(source), Some(placed)) = (self.sources.get(index), self.layout.nodes().get(index)) else {
            return false;
        };
        let above_changed = placed.parent.and_then(|parent| handed.get(parent).copied()) == Some(true);
        let marked = self.fresh || marks.changed(index);
        // A node that drew nothing and still shows nothing, which nothing reaches from above or from itself (a row of
        // a plain list scrolled past, out of sight): the same nothing again, without reading the node.
        if !marked
            && !above_changed
            && !kept.restless.get(index).copied().unwrap_or(true)
            && kept.nodes.get(index).is_some_and(|seen| {
                seen.drew_nothing()
                    && !seen.boxes
                    && seen.parent == placed.parent
                    && seen.placement.visible
                    && placed.visible
            })
            && placed.visible_rect().is_none()
        {
            return false;
        }
        let digest = marked.then(|| crate::digest::digest_of(source));
        // Under another parent it inherits from another node, whatever its own content is; under another key it is
        // another owner to the parts under it.
        let own_changed = self.fresh
            || kept.nodes.get(index).is_some_and(|seen| {
                seen.parent != placed.parent
                    || digest.is_some_and(|digest| seen.digest != digest || seen.key != placed.key)
            });
        // A transform turns about the middle of the box, an owner keeps the clip that holds it and a round clip is the
        // box: a node with any of them hands its subtree something else when it moves.
        let effects = &source.style.effects;
        let boxes_source = effects.transform.is_some() || effects.motion.is_some() || crate::fade::may_round(source);
        let boxed = boxes_source
            && kept
                .nodes
                .get(index)
                .is_some_and(|seen| seen.placement != Placement::of(placed));
        let refade = own_changed || above_changed || boxed;
        let above = refade
            .then(|| placed.parent.and_then(|parent| kept.nodes.get(parent)))
            .flatten()
            .map(|parent| ((parent.text_style.clone(), parent.fade.clone()), parent.owner));
        let restless = kept.restless.get(index).copied().unwrap_or(false);
        let Some(seen) = kept.nodes.get_mut(index) else {
            return false;
        };
        if let Some(digest) = digest {
            seen.digest = digest;
            seen.boxes = boxes_source;
        }
        seen.parent = placed.parent;
        // An unmarked node is the node it was, key and all.
        let mut dirty = own_changed || restless || (marks.changed(index) && seen.key != placed.key);
        let placement = Placement::of(placed);
        if placement != seen.placement {
            // Moved, shown before and after, from where nothing of it showed to where nothing does (a row scrolled
            // past, out of sight): the painter gives such a node no commands and the motion it had, so the same again.
            let unseen_still =
                seen.drew_nothing() && seen.placement.visible && placement.visible && placed.visible_rect().is_none();
            seen.placement = placement;
            dirty |= !unseen_still;
        }
        let mut hands_down = false;
        if refade {
            let (above, owner_above) = above.unzip();
            let (text_above, fade_above) = above.unzip();
            let text_above = text_above.unwrap_or_default();
            let owner_above = owner_above.unwrap_or(0);
            let owner = match owner_mark(source, placed) {
                // A part shows the state of the node above even when others take theirs from it.
                Some(own) if source.style.effects.part => own ^ owner_above.rotate_left(1) | 1,
                Some(own) => own,
                None => owner_above,
            };
            let text_style = text_above.under(source);
            let fade = fade_under(fade_above.as_ref(), source, placed, self.theme);
            let same = text_style == seen.text_style && fade.same(&seen.fade) && owner == seen.owner;
            if !same || self.fresh {
                kept.turned = kept.turned + usize::from(fade.turn.is_some()) - usize::from(seen.fade.turn.is_some());
                seen.text_style = text_style;
                seen.fade = fade;
                seen.owner = owner;
                dirty = true;
                hands_down = true;
                if let Some(slot) = handed.get_mut(index) {
                    *slot = true;
                }
            }
        }
        if !placed.visible {
            // Out of the paint order, which is built again without what the node painted.
            if let Some(restless) = kept.restless.get_mut(index) {
                *restless = false;
            }
            if seen.motion != Motion::None {
                Arc::make_mut(&mut kept.motions).remove(&seen.key);
                seen.motion = Motion::None;
            }
            if seen.key != placed.key {
                seen.key = placed.key.clone();
            }
            dirty = false;
        }
        if let Some(slot) = self.repaint.get_mut(index) {
            *slot = dirty;
        }
        hands_down
    }

    /// The nodes to paint again in paint order, and whether the paint order is the one the kept commands are in.
    fn to_paint(&self, kept: &Kept) -> (Vec<usize>, bool) {
        let nodes = self.layout.nodes();
        let order = self.layout.paint_order_indices();
        if !self.fresh && kept.order_of.as_ref().is_some_and(|kept| Arc::ptr_eq(kept, order)) {
            let mut again: Vec<usize> = set_indices(&self.repaint)
                .filter(|&index| nodes.get(index).is_some_and(|node| node.visible))
                .collect();
            again.sort_unstable_by_key(|&index| nodes.get(index).map_or(0, |node| node.z));
            return (again, true);
        }
        let same_order = !self.fresh && *kept.order == **order;
        let again = order
            .iter()
            .copied()
            .filter(|&index| self.repaint.get(index) == Some(&true))
            .collect();
        (again, same_order)
    }

    /// Paints the marked nodes in paint order and puts their commands where the old ones were, or builds the whole
    /// run of commands again when a count or the order changed.
    pub(super) fn paint(&mut self, kept: &mut Kept, interaction: &Interaction, diagnostics: &mut Diagnostics) {
        let mut painter = Painter::new((self.theme, self.ink), interaction, self.sources, self.layout.nodes());
        let mut scratch: Vec<Arc<Command>> = Vec::new();
        let mut painted: Vec<(usize, usize)> = Vec::new();
        let mut moving: Vec<(NodeKey, Motion)> = Vec::new();
        if self.fresh {
            kept.motions = Arc::default();
        }
        let (again, same_order) = self.to_paint(kept);
        let nodes = self.layout.nodes();
        for index in again {
            let (Some(source), Some(placed), Some(seen)) =
                (self.sources.get(index), nodes.get(index), kept.nodes.get_mut(index))
            else {
                continue;
            };
            let reported = diagnostics.len();
            let start = scratch.len();
            let rings = painter.rings.len();
            let own = painter.paint(source, &seen.text_style, placed, &seen.fade, &mut scratch, diagnostics);
            seen.ringed = painter.rings.len() > rings;
            // The ring reads the box of the first child, which moves and changes without the node.
            let round_its_mark = source.style.effects.focus_ring == Some(FocusRing::Mark)
                && (seen.ringed || scratch.iter().skip(start).any(|command| command.part == Part::Focus));
            if let Some(restless) = kept.restless.get_mut(index) {
                *restless = diagnostics.len() != reported || round_its_mark;
            }
            // Painted for another reason than its place while the place was let be: what it drew now is of here.
            seen.placement = Placement::of(placed);
            let motion = if own == Motion::None { seen.fade.motion } else { own };
            if self.fresh || motion != seen.motion || seen.key != placed.key {
                if seen.motion != Motion::None && !self.fresh {
                    Arc::make_mut(&mut kept.motions).remove(&seen.key);
                }
                if motion != Motion::None {
                    moving.push((placed.key.clone(), motion));
                }
                seen.motion = motion;
                seen.key = placed.key.clone();
            }
            self.resized |= scratch.len() - start != seen.count;
            painted.push((index, start));
        }
        kept.rings.retain(|ring| self.repaint.get(ring.index) == Some(&false));
        kept.rings.append(&mut painter.rings);
        // After every removal: where keys moved between places, a node painted later was at the place of one painted
        // earlier, and its old key is that one's new key.
        if !moving.is_empty() {
            Arc::make_mut(&mut kept.motions).extend(moving);
        }
        let ends = painted.iter().skip(1).map(|(_, start)| *start).chain([scratch.len()]);
        let painted = painted
            .iter()
            .zip(ends)
            .map(|((index, start), end)| (*index, *start..end));
        if !self.resized && same_order {
            for (index, range) in painted {
                let slots = kept
                    .nodes
                    .get(index)
                    .and_then(|seen| kept.commands.get_mut(seen.start..seen.start + seen.count));
                if let (Some(slots), Some(new)) = (slots, scratch.get(range))
                    && slots.len() == new.len()
                {
                    // A node painted again to the same command keeps the old one, which the next list shares.
                    for (slot, new) in slots.iter_mut().zip(new) {
                        if slot.hash != new.hash
                            || slot.part != new.part
                            || slot.key != new.key
                            || slot.moved != new.moved
                            || slot.turn != new.turn
                        {
                            *slot = Arc::clone(new);
                        }
                    }
                }
            }
            kept.order_of = Some(Arc::clone(self.layout.paint_order_indices()));
            return;
        }
        let mut commands: Vec<Arc<Command>> = Vec::with_capacity(kept.commands.len() + scratch.len());
        let mut order = Vec::with_capacity(kept.order.len());
        let mut painted = painted.peekable();
        for placed in self.layout.paint_order() {
            let index = placed.index;
            order.push(index);
            let Some(seen) = kept.nodes.get_mut(index) else {
                continue;
            };
            let start = commands.len();
            match painted.next_if(|(painted, _)| *painted == index) {
                Some((_, range)) => commands.extend_from_slice(scratch.get(range).unwrap_or_default()),
                None => commands.extend_from_slice(
                    kept.commands
                        .get(seen.start..seen.start + seen.count)
                        .unwrap_or_default(),
                ),
            }
            seen.start = start;
            seen.count = commands.len() - start;
        }
        kept.commands = commands;
        kept.order = order;
        kept.order_of = Some(Arc::clone(self.layout.paint_order_indices()));
    }
}
