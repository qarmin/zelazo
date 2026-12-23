//! Sideways scrolling nodes whose content runs with the text (`ViewCx::scrolls_with_text`): from the right, offset zero
//! is where the content ends, so the distance kept while it grows is the one from its right edge.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{PoisonError, atomic::Ordering},
};

use zelazo_ir::{NodeKey, WritingDirection};

use crate::{UiStore, ViewCx};

/// How far each such node scrolled sideways in the last layout; `None` before the first one.
pub(crate) type TextStarts = BTreeMap<NodeKey, Option<f64>>;

impl UiStore {
    pub(crate) fn text_starts_asked(&mut self, asked: BTreeSet<NodeKey>) {
        let last = std::mem::take(&mut self.text_starts);
        self.text_starts = asked
            .into_iter()
            .map(|key| {
                let range = last.get(&key).copied().flatten();
                (key, range)
            })
            .collect();
    }

    /// The nodes that scroll from the right.
    pub fn scrolled_from_right(&self) -> impl Iterator<Item = &NodeKey> {
        self.text_starts.keys()
    }

    /// Where a node whose sideways range is now `range` belongs: a new one nobody scrolled shows its right end, one whose
    /// content grew or shrank stays as far from that end as it was. `None` when it is there already.
    fn text_start_step(&self, key: &NodeKey, range: f64) -> Option<f64> {
        let last = *self.text_starts.get(key)?;
        let offset = self.scroll.get(key).map_or(0.0, |offset| offset.x);
        if last.is_none() && offset != 0.0 {
            return None;
        }
        let grown = range - last.unwrap_or(0.0);
        let x = (offset + grown).clamp(0.0, range.max(0.0));
        (grown != 0.0 && x.to_bits() != offset.to_bits()).then_some(x)
    }

    /// The nodes `hold_text_starts` would move.
    pub fn unheld_text_starts(&self, ranges: &[(NodeKey, f64)]) -> Vec<NodeKey> {
        ranges
            .iter()
            .filter(|(key, range)| self.text_start_step(key, *range).is_some())
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// Takes how far the nodes that scroll from the right do so after a layout, and keeps each as far from its right
    /// end as it was.
    pub fn hold_text_starts(&mut self, ranges: &[(NodeKey, f64)]) {
        for (key, range) in ranges {
            if let Some(x) = self.text_start_step(key, *range) {
                self.scroll.entry(key.clone()).or_default().x = x;
            }
            if let Some(last) = self.text_starts.get_mut(key) {
                *last = Some(*range);
            }
        }
    }
}

impl ViewCx {
    /// Says that what the node with this key scrolls sideways runs with the text (the columns of a table): in a
    /// right-to-left area it shows its right end at first and stays as far from it while the content grows. The offset
    /// still counts from the left. Elsewhere this does nothing. Ask in every build.
    pub fn scrolls_with_text(&self, key: &str) {
        if self.direction() == WritingDirection::Ltr {
            return;
        }
        self.reads.fetch_add(1, Ordering::Relaxed);
        let mut asked = self.text_starts_asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.insert(NodeKey::new(key));
    }

    pub(crate) fn take_text_starts_asked(&self) -> BTreeSet<NodeKey> {
        std::mem::take(&mut *self.text_starts_asked.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_from_the_right_end_is_kept_and_never_leaves_the_range() {
        let key = NodeKey::new("columns");
        let mut ui = UiStore::default();
        ui.text_starts_asked(BTreeSet::from([key.clone()]));
        let laid = |ui: &mut UiStore, range: f64| {
            let ranges = [(key.clone(), range)];
            let moved = ui.unheld_text_starts(&ranges).len();
            ui.hold_text_starts(&ranges);
            (moved, ui.scroll.get(&key).map_or(0.0, |offset| offset.x))
        };
        assert_eq!(laid(&mut ui, 300.0), (1, 300.0));
        assert_eq!(laid(&mut ui, 300.0), (0, 300.0));
        ui.scroll_by(&NodeKey::new("columns"), -100.0, 0.0);
        assert_eq!(laid(&mut ui, 340.0), (1, 240.0));
        assert_eq!(laid(&mut ui, 50.0), (1, 0.0));
        assert_eq!(laid(&mut ui, 0.0), (0, 0.0));
        assert_eq!(laid(&mut ui, 80.0), (1, 80.0), "all of it showed, so its start does");
    }
}
