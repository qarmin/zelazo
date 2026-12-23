//! A tree that lost or gained runs of nodes is solved from the tree kept for the frame before: the nodes of
//! what stayed are kept with everything cached in them, the removed ones go, the new ones are made, and the parents
//! whose children are other nodes now get their new lists.

use taffy::NodeId;
use zelazo_ir::{Code, Diagnostic, LayoutStyle, PlacedRun, Size, Splice};

use crate::{
    engine::{Flat, RawBox, raw_box},
    measure_key::{MeasureKey, key_of, remeasure_retyped},
    remember::{Remembered, shape_of, taffy_style},
};

fn cannot(why: &str) -> Diagnostic {
    Diagnostic::new(
        Code::LayoutFailed,
        format!("the kept layout cannot take the new tree: {why}"),
    )
}

impl Remembered {
    /// Brings the kept tree to the shape of `flat`. An error leaves it in no usable state: the caller builds anew.
    pub(crate) fn splice(&mut self, flat: &[Flat<'_>], splice: &Splice, viewport: Size<f32>) -> Result<(), Diagnostic> {
        let runs: Vec<PlacedRun> = splice.placed_runs().collect();
        let ends_inside = runs.last().is_none_or(|last| last.old_end() <= self.ids.len());
        let fits =
            splice.at() > 0 && ends_inside && self.ids.len() + splice.inserted() == flat.len() + splice.removed();
        if !fits {
            return Err(cannot("the splice is not between the two trees"));
        }
        let regroup = self.regrouped(flat, splice)?;
        let gave_typography = self.gives_typography();
        for run in &runs {
            for id in self.ids.get(run.run.at..run.old_end()).unwrap_or_default() {
                self.tree.remove(*id);
            }
        }
        // From the last run back, so the old places of the runs before it stay where they were.
        for run in runs.iter().rev() {
            self.replace_run(flat, *run, viewport);
        }
        self.not_finite = self
            .not_finite
            .iter()
            .filter_map(|&index| splice.after(index))
            .collect();
        self.shapes = flat.iter().map(shape_of).collect();
        // The nodes behind the first run are further down or up the pre-order now.
        for (index, &id) in self.ids.iter().enumerate().skip(splice.at()) {
            self.tree.set_index(id, index);
        }
        // A kept text may have come from under a node that gave it its typography, or got under one.
        if gave_typography || self.gives_typography() {
            remeasure_retyped(flat, 0..flat.len(), (&mut self.keys, &self.ids), &mut self.tree);
        }
        self.regroup(flat, &regroup);
        self.unsolve_orphans(flat);
        Ok(())
    }

    fn gives_typography(&self) -> bool {
        self.keys
            .iter()
            .any(|key| matches!(key, MeasureKey::Container(Some(_))))
    }

    /// The nodes of one run give way to new ones, made for the nodes of `flat` the run inserts.
    fn replace_run(&mut self, flat: &[Flat<'_>], run: PlacedRun, viewport: Size<f32>) {
        let (old, new) = (run.run.at..run.old_end(), run.new_at..run.new_end());
        let default = LayoutStyle::default();
        let (mut styles, mut ids) = (Vec::new(), Vec::new());
        for (index, entry) in flat.iter().enumerate().take(new.end).skip(new.start) {
            let style = if entry.node.layout.is_finite() {
                &entry.node.layout
            } else {
                &default
            };
            let taffy = taffy_style(index, style, viewport);
            ids.push(self.tree.add(taffy, entry.node.kind.is_leaf_only(), index));
            styles.push(self.style_pool.share_clone(style));
        }
        self.styles.splice(old.clone(), styles);
        self.ids.splice(old.clone(), ids);
        self.keys.splice(
            old.clone(),
            flat.iter()
                .enumerate()
                .take(new.end)
                .skip(new.start)
                .map(|(index, entry)| key_of(flat, index, entry)),
        );
        let unsolved: RawBox = raw_box(&taffy::Layout::new());
        self.boxes
            .splice(old.clone(), std::iter::repeat_n(unsolved, run.run.inserted));
        self.moved.splice(old, std::iter::repeat_n(true, run.run.inserted));
    }

    /// A node under a node that keeps no children is not solved, nor is anything under it: whatever box it had
    /// when it was somewhere else is not its box.
    fn unsolve_orphans(&mut self, flat: &[Flat<'_>]) {
        let mut orphan = vec![false; flat.len()];
        for (index, entry) in flat.iter().enumerate() {
            let above = entry.parent.and_then(|parent| flat.get(parent).zip(orphan.get(parent)));
            if !above.is_some_and(|(parent, orphan)| *orphan || parent.node.kind.is_leaf_only()) {
                continue;
            }
            let places = (orphan.get_mut(index), self.ids.get(index), self.boxes.get_mut(index));
            if let (Some(orphan), Some(&id), Some(kept)) = places {
                *orphan = true;
                let unsolved = self.tree.unsolve(id);
                if !crate::remember::same_bits(kept, &unsolved) {
                    *kept = unsolved;
                    if let Some(moved) = self.moved.get_mut(index) {
                        *moved = true;
                    }
                }
            }
        }
    }

    /// The nodes whose children are other nodes than they were: the parent of every new node and both parents of
    /// a node that moved. A removed node leaves its parent by being removed.
    fn regrouped(&self, flat: &[Flat<'_>], splice: &Splice) -> Result<Vec<bool>, Diagnostic> {
        let mut regroup = vec![false; flat.len()];
        let mut mark = |index: Option<usize>| {
            if let Some(slot) = index.and_then(|index| regroup.get_mut(index)) {
                *slot = true;
            }
        };
        for (index, entry) in flat.iter().enumerate() {
            let Some(before) = splice.before(index) else {
                mark(entry.parent);
                continue;
            };
            let Some(shape) = self.shapes.get(before) else {
                return Err(cannot("a node has no place in the kept tree"));
            };
            if shape.leaf != entry.node.kind.is_leaf_only() {
                return Err(cannot("a node turned into a leaf or back"));
            }
            let was_under = shape.parent.and_then(|parent| splice.after(parent));
            if was_under != entry.parent {
                mark(entry.parent);
                mark(was_under);
            }
        }
        Ok(regroup)
    }

    fn regroup(&mut self, flat: &[Flat<'_>], regroup: &[bool]) {
        let mut place = vec![usize::MAX; flat.len()];
        let mut lists: Vec<(usize, Vec<NodeId>)> = Vec::new();
        for (index, _) in regroup.iter().enumerate().filter(|(_, regroup)| **regroup) {
            if let Some(slot) = place.get_mut(index) {
                *slot = lists.len();
                lists.push((index, Vec::new()));
            }
        }
        for (entry, id) in flat.iter().zip(&self.ids) {
            let list = entry
                .parent
                .and_then(|parent| place.get(parent))
                .and_then(|place| lists.get_mut(*place));
            if let Some((_, children)) = list {
                children.push(*id);
            }
        }
        for (index, children) in lists {
            let (Some(entry), Some(id)) = (flat.get(index), self.ids.get(index)) else {
                continue;
            };
            // A leaf keeps no children, as when the tree is built: validation reports the ones it was given.
            if !entry.node.kind.is_leaf_only() {
                self.tree.set_children(*id, &children);
            }
        }
    }
}
