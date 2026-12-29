use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use zelazo_ir::{NodeKey, Room, Size, WritingDirection};

use super::ViewCx;
use crate::Element;

/// What the last layout said about the nodes a view may ask of `ViewCx`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaidSizes {
    /// The box of every scrolling node and of every node the view measures (`ViewCx::viewport`, `ViewCx::size`).
    pub boxes: BTreeMap<NodeKey, Size<f32>>,
    /// How large the content of every scrolling node is: its box and what scrolls beyond it (`ViewCx::content`).
    pub contents: BTreeMap<NodeKey, Size<f32>>,
}

/// Which kinds of laid out sizes a view has read so far; a kind nobody reads need not be collected after a layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LaidReads {
    pub boxes: bool,
    pub contents: bool,
}

/// Boxes and contents are read apart: a virtual list follows its viewport and is not built again when what it
/// built makes its content taller.
#[derive(Clone, Default)]
pub(super) struct Laid {
    sizes: Arc<LaidSizes>,
    box_read: Arc<AtomicBool>,
    content_read: Arc<AtomicBool>,
}

fn changed<'a>(
    old: &'a BTreeMap<NodeKey, Size<f32>>,
    new: &'a BTreeMap<NodeKey, Size<f32>>,
) -> impl Iterator<Item = &'a NodeKey> {
    new.iter()
        .filter(|&(key, size)| old.get(key) != Some(size))
        .map(|(key, _)| key)
}

impl Laid {
    /// The same sizes, of which nothing is read yet.
    pub(super) fn unread(&self) -> Self {
        Self {
            sizes: Arc::clone(&self.sizes),
            ..Self::default()
        }
    }

    fn read_changed<'a>(&'a self, sizes: &'a LaidSizes) -> impl Iterator<Item = &'a NodeKey> {
        let boxes = self
            .box_read
            .load(Ordering::Relaxed)
            .then(|| changed(&self.sizes.boxes, &sizes.boxes));
        let contents = self
            .content_read
            .load(Ordering::Relaxed)
            .then(|| changed(&self.sizes.contents, &sizes.contents));
        boxes.into_iter().flatten().chain(contents.into_iter().flatten())
    }
}

impl ViewCx {
    pub(crate) fn laid_reads(&self) -> LaidReads {
        LaidReads {
            boxes: self.laid.box_read.load(Ordering::Relaxed),
            contents: self.laid.content_read.load(Ordering::Relaxed),
        }
    }

    /// A view read a box or a content size that is another in `sizes` than the view was built with.
    pub(crate) fn reads_other_viewports(&self, sizes: &LaidSizes) -> bool {
        self.laid.read_changed(sizes).next().is_some()
    }

    /// Replaces the laid out sizes and returns the nodes whose size a view read and is new, and whether it had none
    /// before; empty when nothing has to be built again.
    pub(crate) fn set_viewports(&mut self, sizes: LaidSizes) -> Vec<(NodeKey, bool)> {
        if *self.laid.sizes == sizes {
            return Vec::new();
        }
        let mut changed: Vec<NodeKey> = self.laid.read_changed(&sizes).cloned().collect();
        changed.sort_unstable();
        changed.dedup();
        let last = std::mem::replace(&mut self.laid.sizes, Arc::new(sizes));
        let known = |key: &NodeKey| last.boxes.contains_key(key) || last.contents.contains_key(key);
        changed
            .into_iter()
            .map(|key| {
                let first = !known(&key);
                (key, first)
            })
            .collect()
    }

    /// How large the scrolling node with this key was in the last layout; `None` before the first one. A view that
    /// reads it is built again when the size changes, so it can depend on its own laid out size.
    pub fn viewport(&self, key: &str) -> Option<Size<f32>> {
        self.laid.box_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.laid.sizes.boxes.get(&self.key(key)).copied()
    }

    /// How large the content of the scrolling node with this key was in the last layout: its box and what scrolls
    /// beyond it on each axis; `None` before the first layout. A view that reads it is built again when the content
    /// grows or shrinks (a dialog that shows dividers only while its body scrolls, a menu as tall as its items).
    pub fn content(&self, key: &str) -> Option<Size<f32>> {
        self.laid.content_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.laid.sizes.contents.get(&self.key(key)).copied()
    }

    /// How large the node with this key was in the last layout, whatever node it is; `None` before the first layout
    /// after a build asked and for a key no node has. A view that reads it is built again when the size changes, so
    /// it can follow its own laid out size (a list item that puts its icons at the top once it is 80px high). A size
    /// that depends on what the view builds from it settles within a few layouts or stays where the last one left it.
    pub fn size(&self, key: &str) -> Option<Size<f32>> {
        self.laid.box_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        let size = self.laid.sizes.boxes.get(&key).copied();
        self.measured
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .asked
            .insert(key);
        size
    }

    /// How large `element` would be in `room`, its margins included, before it is put anywhere: whether a row of
    /// buttons fits, the least width of a pane. `None` without a text engine (a bare `Runtime` in a unit test).
    ///
    /// The element is laid out apart from the view and from nothing, so a view that asks about a large subtree pays for
    /// its layout in every build. Its texts have the type of the theme where neither they nor a box inside the
    /// element names another: a typography given by a parent outside of it is not known here.
    pub fn measure<Msg>(&self, element: &Element<Msg>, room: Room) -> Option<Size<f32>> {
        let metrics = self.text_metrics.as_ref()?;
        let node = &element.node;
        let turned = self.direction() == WritingDirection::Rtl && node.style.effects.direction.is_none();
        if turned || self.longer_texts {
            let mut node = node.clone();
            if turned {
                node.style.effects.direction = Some(WritingDirection::Rtl);
            }
            if self.longer_texts {
                zelazo_ir::pseudo_tree(&mut node);
            }
            return metrics.tree_size(&node, &self.theme, room);
        }
        metrics.tree_size(node, &self.theme, room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(width: f32, content: f32) -> LaidSizes {
        let key = NodeKey::new("list");
        LaidSizes {
            boxes: BTreeMap::from([(key.clone(), Size { width, height: 100.0 })]),
            contents: BTreeMap::from([(key, Size { width, height: content })]),
        }
    }

    #[test]
    fn viewports_ask_for_a_rebuild_only_when_read_and_changed() {
        let mut cx = ViewCx::default();
        assert!(
            cx.set_viewports(sizes(200.0, 100.0)).is_empty(),
            "nobody reads viewports yet"
        );
        assert_eq!(cx.viewport("list").map(|size| size.width), Some(200.0));
        assert_eq!(cx.viewport("other"), None);
        assert!(cx.set_viewports(sizes(200.0, 100.0)).is_empty(), "nothing changed");
        assert!(
            cx.set_viewports(sizes(200.0, 900.0)).is_empty(),
            "nobody reads contents"
        );
        assert_eq!(cx.set_viewports(sizes(300.0, 900.0)), [(NodeKey::new("list"), false)]);
    }

    #[test]
    fn a_content_read_asks_for_a_rebuild_when_the_content_changes() {
        let mut cx = ViewCx::default();
        assert!(cx.set_viewports(sizes(200.0, 100.0)).is_empty());
        assert_eq!(cx.content("list").map(|size| size.height), Some(100.0));
        assert!(cx.reads_other_viewports(&sizes(200.0, 400.0)));
        assert_eq!(cx.set_viewports(sizes(200.0, 400.0)), [(NodeKey::new("list"), false)]);
        assert_eq!(cx.content("list").map(|size| size.height), Some(400.0));
        assert_eq!(
            cx.set_viewports(sizes(300.0, 500.0)),
            [(NodeKey::new("list"), false)],
            "a node whose box and content both changed is told once"
        );
    }
}
