//! Scrolling nodes whose content starts at the right or at the bottom: those a view says run with the text
//! (`ViewCx::scrolls_with_text`) and those laid from there (a reversed row or column). Offset zero is the other end, so
//! the distance kept while the content grows is the one from its start.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{PoisonError, atomic::Ordering},
};

use zelazo_ir::{NodeKey, WritingDirection};

use crate::{UiStore, ViewCx};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StartAxis {
    Across,
    Down,
}

/// How far a node that starts at its far end scrolls along one axis in a layout.
#[derive(Clone, Debug, PartialEq)]
pub struct FarStart {
    pub key: NodeKey,
    pub axis: StartAxis,
    pub range: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Held {
    /// How far the node scrolled in the last layout; `None` before the first one.
    range: Option<f64>,
    /// The view says so; else the layout does.
    asked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FarStarts {
    held: BTreeMap<(NodeKey, StartAxis), Held>,
    /// What a view sent to an offset of its own since the last layout.
    sent: BTreeSet<(NodeKey, StartAxis)>,
}

impl FarStarts {
    pub(crate) fn sent_to(&mut self, key: &NodeKey, axis: StartAxis) {
        self.sent.insert((key.clone(), axis));
    }

    /// The next layout is the first one of this node again.
    pub(crate) fn forget(&mut self, key: &NodeKey) {
        for ((held, _), start) in &mut self.held {
            if held == key {
                start.range = None;
            }
        }
    }
}

impl UiStore {
    pub(crate) fn far_starts_asked(&mut self, asked: BTreeSet<NodeKey>) {
        let held = &mut self.far_starts.held;
        for held in held.values_mut() {
            held.asked = false;
        }
        for key in asked {
            held.entry((key, StartAxis::Across)).or_default().asked = true;
        }
    }

    /// The nodes a view says scroll sideways from the right.
    pub fn scrolled_from_right(&self) -> impl Iterator<Item = &NodeKey> {
        let held = self.far_starts.held.iter();
        held.filter(|(_, held)| held.asked).map(|((key, _), _)| key)
    }

    fn offset_along(&self, key: &NodeKey, axis: StartAxis) -> f64 {
        let offset = self.scroll.get(key).copied().unwrap_or_default();
        match axis {
            StartAxis::Across => offset.x,
            StartAxis::Down => offset.y,
        }
    }

    /// Where a node that scrolls as far as `start` says belongs: a new one nobody scrolled shows its start, one whose
    /// content grew or shrank stays as far from it as it was. `None` when it is there already, or when the view sent
    /// it elsewhere.
    fn far_start_step(&self, start: &FarStart) -> Option<f64> {
        let place = (start.key.clone(), start.axis);
        if self.far_starts.sent.contains(&place) {
            return None;
        }
        let last = self.far_starts.held.get(&place).and_then(|held| held.range);
        let offset = self.offset_along(&start.key, start.axis);
        if last.is_none() && offset != 0.0 {
            return None;
        }
        let grown = start.range - last.unwrap_or(0.0);
        let to = (offset + grown).clamp(0.0, start.range.max(0.0));
        (grown != 0.0 && to.to_bits() != offset.to_bits()).then_some(to)
    }

    /// The nodes `hold_far_starts` would move.
    pub fn unheld_far_starts(&self, starts: &[FarStart]) -> Vec<NodeKey> {
        starts
            .iter()
            .filter(|start| self.far_start_step(start).is_some())
            .map(|start| start.key.clone())
            .collect()
    }

    /// Takes how far every node that starts at its far end scrolls after a layout, and keeps each as far from its
    /// start as it was; the offsets it changed, by how much, for whatever moves such a node to go on from there.
    pub fn hold_far_starts(&mut self, starts: &[FarStart]) -> Vec<(NodeKey, StartAxis, f64)> {
        let mut moved = Vec::new();
        for start in starts {
            if let Some(to) = self.far_start_step(start) {
                let mut offset = self.scroll.get(&start.key).copied().unwrap_or_default();
                let along = match start.axis {
                    StartAxis::Across => &mut offset.x,
                    StartAxis::Down => &mut offset.y,
                };
                moved.push((start.key.clone(), start.axis, to - *along));
                *along = to;
                self.settle_scroll(&start.key, offset);
            }
        }
        let mut before = std::mem::take(&mut self.far_starts.held);
        self.far_starts.sent.clear();
        self.far_starts.held = starts
            .iter()
            .map(|start| {
                let place = (start.key.clone(), start.axis);
                let asked = before.remove(&place).is_some_and(|held| held.asked);
                let range = Some(start.range);
                (place, Held { range, asked })
            })
            .collect();
        // Asked for and not laid out: the next layout is its first.
        self.far_starts
            .held
            .extend(before.into_iter().filter(|(_, held)| held.asked));
        moved
    }
}

impl ViewCx {
    /// Says that what the node with this key scrolls sideways runs with the text (the columns of a table): in a
    /// right-to-left area it shows its right end at first and stays as far from it while the content grows. The offset
    /// still counts from the left. Elsewhere this does nothing. Ask in every build. A box with `row_direction` as its
    /// own direction does this without being told.
    pub fn scrolls_with_text(&self, key: &str) {
        if self.direction() == WritingDirection::Ltr {
            return;
        }
        self.reads.fetch_add(1, Ordering::Relaxed);
        let mut asked = self.far_starts_asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.insert(self.key(key));
    }

    pub(crate) fn take_far_starts_asked(&self) -> BTreeSet<NodeKey> {
        std::mem::take(&mut *self.far_starts_asked.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid(ui: &mut UiStore, axis: StartAxis, range: f64) -> (usize, f64) {
        let key = NodeKey::new("columns");
        let starts = [FarStart {
            key: key.clone(),
            axis,
            range,
        }];
        let moved = ui.unheld_far_starts(&starts).len();
        ui.hold_far_starts(&starts);
        (moved, ui.offset_along(&key, axis))
    }

    #[test]
    fn the_distance_from_the_start_is_kept_and_never_leaves_the_range() {
        for (axis, by) in [(StartAxis::Across, (-100.0, 0.0)), (StartAxis::Down, (0.0, -100.0))] {
            let mut ui = UiStore::default();
            assert_eq!(laid(&mut ui, axis, 300.0), (1, 300.0));
            assert_eq!(laid(&mut ui, axis, 300.0), (0, 300.0));
            ui.scroll_by(&NodeKey::new("columns"), by.0, by.1);
            assert_eq!(laid(&mut ui, axis, 340.0), (1, 240.0));
            assert_eq!(laid(&mut ui, axis, 50.0), (1, 0.0));
            assert_eq!(laid(&mut ui, axis, 0.0), (0, 0.0));
            assert_eq!(
                laid(&mut ui, axis, 80.0),
                (1, 80.0),
                "all of it showed, so its start does"
            );
        }
    }

    #[test]
    fn what_a_view_asked_for_is_remembered_over_builds_and_forgotten_when_it_stops() {
        let key = NodeKey::new("columns");
        let mut ui = UiStore::default();
        ui.far_starts_asked(BTreeSet::from([key.clone()]));
        assert_eq!(ui.scrolled_from_right().collect::<Vec<_>>(), [&key]);
        ui.hold_far_starts(&[]);
        assert_eq!(ui.scrolled_from_right().count(), 1, "not laid out yet");
        assert_eq!(laid(&mut ui, StartAxis::Across, 300.0), (1, 300.0));
        ui.far_starts_asked(BTreeSet::from([key]));
        assert_eq!(laid(&mut ui, StartAxis::Across, 310.0), (1, 310.0));
        ui.far_starts_asked(BTreeSet::new());
        assert_eq!(ui.scrolled_from_right().count(), 0);
        ui.hold_far_starts(&[]);
        assert_eq!(ui.far_starts, FarStarts::default());
    }

    #[test]
    fn an_offset_the_view_asked_for_stays() {
        let mut ui = UiStore::default();
        ui.far_starts.sent_to(&NodeKey::new("columns"), StartAxis::Across);
        assert_eq!(laid(&mut ui, StartAxis::Across, 300.0), (0, 0.0));
        assert_eq!(laid(&mut ui, StartAxis::Across, 320.0), (1, 20.0));
    }
}
