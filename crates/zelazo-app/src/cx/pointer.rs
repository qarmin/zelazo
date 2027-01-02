//! What a view asks about the pointer: where it is over a node, hover and press, and how far a node has appeared.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::Ordering,
};

use zelazo_ir::{Node, NodeKey};

use super::{FRAME_MS, ViewCx};
use crate::UiStore;

/// What a view asked of where the pointer is over its nodes.
#[derive(Default)]
pub(super) struct PointerRead {
    /// The nodes asked whether the pointer is over them.
    hovered: BTreeSet<NodeKey>,
    pressed: BTreeSet<NodeKey>,
    /// The nodes asked for the very place.
    places: BTreeSet<NodeKey>,
    parts: BTreeMap<NodeKey, Vec<PartRead>>,
}

struct PartRead {
    part: Box<dyn Fn(f32, f32) -> Option<usize> + Send + Sync>,
    told: Option<usize>,
}

impl ViewCx {
    /// Whether a view asked where the pointer is over any node.
    pub fn reads_pointer(&self) -> bool {
        let read = self.pointer_read();
        !read.places.is_empty() || !read.parts.is_empty()
    }

    /// Whether a view asked where the pointer is over this node, so a move within it may be worth building it again.
    pub fn reads_pointer_over(&self, key: &NodeKey) -> bool {
        let read = self.pointer_read();
        read.places.contains(key) || read.parts.contains_key(key)
    }

    fn pointer_read(&self) -> std::sync::MutexGuard<'_, PointerRead> {
        self.pointer_read
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The node about which the pointer in `ui` gives the view another answer than it was built from.
    pub(super) fn stale_pointer(&self, ui: &UiStore) -> Option<NodeKey> {
        let read = self.pointer_read();
        let changed = |asked: &BTreeSet<NodeKey>, was: &Option<NodeKey>, is: &Option<NodeKey>| {
            let nodes = is.iter().chain(was).filter(|_| was != is);
            nodes.filter(|key| asked.contains(*key)).min().cloned()
        };
        let on = |key: &NodeKey| ui.pointer.filter(|_| ui.hover.as_ref() == Some(key));
        let other_part = |(key, parts): &(&NodeKey, &Vec<PartRead>)| {
            let at = on(key);
            parts
                .iter()
                .any(|read| at.and_then(|(x, y)| (read.part)(x, y)) != read.told)
        };
        changed(&read.hovered, &self.hover, &ui.hover)
            .or_else(|| changed(&read.pressed, &self.pressed, &ui.pressed))
            .or_else(|| {
                let moved = ui.hover.as_ref().filter(|_| self.pointer != ui.pointer)?;
                read.places.get(moved).cloned()
            })
            .or_else(|| read.parts.iter().find(other_part).map(|(key, _)| key.clone()))
    }

    /// Where the pointer is over the interactive node with this key, in its coordinates; `None` when it is not
    /// over it. A view that asks is built again on every move of the pointer over that node and when it leaves;
    /// for the row or the swatch under the pointer [`Self::pointed_part`] builds far fewer.
    pub fn pointer_over(&self, key: &str) -> Option<(f32, f32)> {
        self.pointer_read().places.insert(self.key(key));
        self.reads.fetch_add(1, Ordering::Relaxed);
        if self.is_hovered(key) { self.pointer } else { None }
    }

    /// Which part of the interactive node with this key the pointer is on, a row of a list that is one node; `None`
    /// when it is on none or not over the node. `part` tells it from where the pointer is in the coordinates of the
    /// node. A view that asks is built again only when the pointer comes to another part.
    pub fn pointed_part(
        &self,
        key: &str,
        part: impl Fn(f32, f32) -> Option<usize> + Send + Sync + 'static,
    ) -> Option<usize> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let over = self.hover.as_ref().is_some_and(|hovered| self.is_key_of(hovered, key));
        let told = self.pointer.filter(|_| over).and_then(|(x, y)| part(x, y));
        let read = PartRead {
            part: Box::new(part),
            told,
        };
        self.pointer_read().parts.entry(self.key(key)).or_default().push(read);
        told
    }

    /// Whether the pointer is over the interactive node with this key.
    pub fn is_hovered(&self, key: &str) -> bool {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.pointer_read().hovered.insert(self.key(key));
        self.hover.as_ref().is_some_and(|hovered| self.is_key_of(hovered, key))
    }

    /// Whether a press is down on the interactive node with this key: what a look the `-pressed` colors cannot give is
    /// drawn from (a key that shows its character larger over itself while held). A view that asks is built again when
    /// a press on that node goes down or up.
    pub fn is_pressed(&self, key: &str) -> bool {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.pointer_read().pressed.insert(self.key(key));
        self.pressed
            .as_ref()
            .is_some_and(|pressed| self.is_key_of(pressed, key))
    }

    /// The node that is dragged now ([`crate::Element::carries`]) and where the pointer is; `None` when none is. A view
    /// that asks is built again at every step of the drag.
    pub fn carried(&self) -> Option<&crate::Carried> {
        self.carried_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.carried.as_ref()
    }

    /// Where on the node with this key the pointer holds something the node would take (it has a message for
    /// [`crate::DragOver::Over`]), in the coordinates of the node: for the look of a place to drop, with nothing kept in the
    /// state. `None` while nothing is over it or it refuses. As [`Self::carried`], built again at every step of the drag.
    pub fn carried_over(&self, key: &str) -> Option<(f32, f32)> {
        let over = self.carried()?.over.as_ref()?;
        self.is_key_of(&over.key, key).then_some((over.x, over.y))
    }

    /// Whether what is dragged now comes from the node with this key.
    pub fn carries(&self, key: &str) -> bool {
        self.carried().is_some_and(|carried| self.is_key_of(&carried.from, key))
    }

    /// Whether the hint of the node with this key shows now: the pointer rested for [`crate::TOOLTIP_DELAY_MS`] on it or
    /// on anything in it that has no hint of its own, whether or not that listens for anything, or the keyboard moved
    /// the focus there. Right after another hint it takes [`crate::NEXT_TOOLTIP_DELAY_MS`]. A press, a key or the wheel
    /// closes it until the pointer or the focus comes again. The view is built again when it is due.
    pub fn shows_hint(&self, key: &str) -> bool {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        let shows = self.hints.shown(self.now_ms).contains(&Some(&key));
        self.hints_asked().nodes.insert(key);
        shows
    }

    /// The text in the node `around` that the pointer has rested on as for [`Self::shows_hint`], one of a single line
    /// that ends in an ellipsis where it has to: what is around many texts asks once instead of measuring each of
    /// them. Whether anything of the text is hidden is not known here ([`Self::wrap_width`] and [`Self::text_width`]
    /// tell). A node with a hint of its own between the two goes first; a text with one is named here too. In
    /// [`ViewCx::scoped`] the text goes by its key in that subtree.
    pub fn rested_text(&self, around: &str) -> Option<&str> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.hints_asked().around_texts.insert(self.key(around));
        self.name_here(self.hints.shown(self.now_ms)[0]?)
    }

    fn hints_asked(&self) -> std::sync::MutexGuard<'_, crate::hints::HintsAsked> {
        self.hints_asked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Where on the node with this key the pointer rested when its hint came; `None` when the hint does not show, or
    /// shows for the keyboard. On a large node the hint belongs beside the pointer.
    pub fn hint_point(&self, key: &str) -> Option<crate::HintPoint> {
        self.hints.point_on(&self.key(key), self.now_ms)
    }

    pub(crate) fn reads_hints(&self) -> bool {
        self.hints_asked().any()
    }

    /// When the view has to be built again for the hint the pointer rests on.
    pub(crate) fn hint_due(&self, ui: &UiStore) -> Option<u64> {
        ui.hints.next_ms(self.now_ms)
    }

    /// The node whose hint belongs to the innermost of `line`, the nodes from the root down to one.
    pub(crate) fn hint_in(&self, line: &[&Node]) -> Option<NodeKey> {
        self.hints_asked().hint_in(line)
    }

    pub(crate) fn tells_whole_text(&self, line: &[&Node]) -> bool {
        self.hints_asked().text_in(line).is_some()
    }

    /// Whether the pointer has rested on this node for `delay_ms`; when it is there but not that long yet, the view
    /// is built again once it has, with no message and no polling.
    pub fn hovered_for(&self, key: &str, delay_ms: u64) -> bool {
        if !self.is_hovered(key) {
            return false;
        }
        let due = self.hover_since_ms.saturating_add(delay_ms);
        if self.now_ms >= due {
            return true;
        }
        self.wake_at(due);
        false
    }

    /// How far a node that came into the view is through an appearance of `duration_ms` on the application clock,
    /// from 0 on the first build that asks about `key` to 1: what a popup that grows open is drawn from (egui
    /// `animate_value_with_time`). Until it is 1 the view is built again every frame; a build that does not ask about
    /// `key` forgets it, so the next one starts over.
    pub fn appearing(&self, key: &str, duration_ms: u64) -> f32 {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let since = {
            let mut appearances = self
                .appearances
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let key = self.key(key);
            let since = appearances
                .asked
                .get(&key)
                .or_else(|| appearances.shown.get(&key))
                .copied()
                .unwrap_or(self.now_ms);
            appearances.asked.insert(key, since);
            since
        };
        let elapsed = self.now_ms.saturating_sub(since);
        if elapsed >= duration_ms {
            return 1.0;
        }
        self.wake_at((self.now_ms + FRAME_MS).min(since + duration_ms));
        elapsed as f32 / duration_ms as f32
    }

    /// The nodes the build just done asked `appearing` about are the ones the next build remembers.
    pub(crate) fn end_appearances(&self) {
        let mut appearances = self
            .appearances
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        appearances.shown = std::mem::take(&mut appearances.asked);
    }
}
