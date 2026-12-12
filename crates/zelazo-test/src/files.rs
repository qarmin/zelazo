//! Files dragged from another application (a file manager) onto the window: the nearest node at the pointer that
//! listens for them (`Element::on_files`) hears them, or the first such node in the tree when none is under it.

use std::path::PathBuf;

use zelazo_app::{EventData, FileDrop};
use zelazo_ir::{EventKind, Node, NodeKey};
use zelazo_layout::Point;

use crate::error::HarnessError;
use crate::harness::HarnessCore;
use crate::selector::Selector;

impl HarnessCore {
    /// Files dragged over the target (its middle, or the point), not let go yet; the node that heard them.
    pub fn hover_files(
        &mut self,
        selector: impl Into<Selector>,
        paths: Vec<PathBuf>,
    ) -> Result<Option<NodeKey>, HarnessError> {
        self.place_pointer(selector.into())?;
        self.files_at_pointer(FileDrop::Hovered(paths))
    }

    /// Files let go over the target (its middle, or the point); the node that heard them.
    pub fn drop_files(
        &mut self,
        selector: impl Into<Selector>,
        paths: Vec<PathBuf>,
    ) -> Result<Option<NodeKey>, HarnessError> {
        self.place_pointer(selector.into())?;
        self.files_at_pointer(FileDrop::Dropped(paths))
    }

    /// Files dragged over the window, dropped on it or taken away, where the pointer is: what a window does with the
    /// files of its system's drag and drop. The node dragged over before hears `Left` when another one hears these.
    pub fn files_at_pointer(&mut self, drop: FileDrop) -> Result<Option<NodeKey>, HarnessError> {
        let target = match drop {
            FileDrop::Left => None,
            FileDrop::Hovered(_) | FileDrop::Dropped(_) => self.files_listener(),
        };
        if let Some(before) = self.files_over.take().filter(|before| Some(before) != target.as_ref())
            && self.runtime.node().find(&before).is_some()
        {
            self.dispatch(&before, &EventData::Files(FileDrop::Left))?;
            self.dirty = true;
        }
        let Some(key) = target else {
            return Ok(None);
        };
        let hovering = matches!(drop, FileDrop::Hovered(_));
        self.dispatch(&key, &EventData::Files(drop))?;
        self.dirty = true;
        self.files_over = hovering.then(|| key.clone());
        Ok(Some(key))
    }

    fn place_pointer(&mut self, selector: Selector) -> Result<(), HarnessError> {
        let (x, y) = self.window_point(selector)?;
        self.pointer = Some(Point { x, y });
        self.sync_pointer();
        Ok(())
    }

    /// The nearest node at the pointer, or above it, that listens for files; the first in the tree when none does.
    fn files_listener(&mut self) -> Option<NodeKey> {
        let listens = |node: &&Node| node.listens.contains(EventKind::Files);
        let under = match (self.pointer, self.layout().ok()) {
            (Some(point), Some(layout)) => layout.hit_test(point).map(|top| top.key.clone()),
            _ => None,
        };
        let root = self.runtime.node();
        if let Some(found) = under.and_then(|key| root.lineage(&key).into_iter().rev().find(listens)) {
            return Some(found.key.clone());
        }
        let mut first = None;
        root.visit_indexed(|node, _| {
            if first.is_none() && listens(&node) {
                first = Some(node.key.clone());
            }
        });
        first
    }
}
