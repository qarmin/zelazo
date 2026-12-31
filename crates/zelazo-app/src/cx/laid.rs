use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use rustc_hash::FxHashSet;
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
    /// How wide the nodes of `boxes` are before their boxes are rounded to whole pixels (`ViewCx::wrap_width`).
    pub wrap_widths: BTreeMap<NodeKey, f32>,
}

/// Which kinds of laid out sizes a view has read so far; a kind nobody reads need not be collected after a layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LaidReads {
    pub boxes: bool,
    pub contents: bool,
    pub wrap_widths: bool,
}

/// Boxes and contents are read apart: a virtual list follows its viewport and is not built again when what it
/// built makes its content taller.
#[derive(Clone, Default)]
pub(super) struct Laid {
    sizes: Arc<LaidSizes>,
    boxes: Asked,
    contents: Asked,
    wrap_widths: Asked,
}

/// Whose sizes of one kind the views asked for.
#[derive(Clone, Default)]
struct Asked {
    /// Any view, so far.
    ever: Arc<AtomicBool>,
    /// The last build.
    nodes: Arc<Mutex<FxHashSet<NodeKey>>>,
}

impl Asked {
    fn note(&self, key: &NodeKey) {
        self.ever.store(true, Ordering::Relaxed);
        let mut nodes = self.nodes.lock().unwrap_or_else(PoisonError::into_inner);
        if !nodes.contains(key) {
            nodes.insert(key.clone());
        }
    }

    fn is_ever(&self) -> bool {
        self.ever.load(Ordering::Relaxed)
    }

    /// The nodes asked for whose size is another in `new`; one the layout does not have changed nothing.
    fn changed<T: PartialEq>(&self, old: &BTreeMap<NodeKey, T>, new: &BTreeMap<NodeKey, T>) -> Vec<NodeKey> {
        let nodes = self.nodes.lock().unwrap_or_else(PoisonError::into_inner);
        let is_new = |key: &&NodeKey| new.get(key).is_some_and(|size| old.get(key) != Some(size));
        nodes.iter().filter(is_new).cloned().collect()
    }
}

impl Laid {
    /// The same sizes, of which nothing is read yet.
    pub(super) fn unread(&self) -> Self {
        Self {
            sizes: Arc::clone(&self.sizes),
            ..Self::default()
        }
    }

    /// The same sizes for the next build, which has asked for none yet.
    pub(super) fn for_a_build(&self) -> Self {
        let anew = |asked: &Asked| Asked {
            ever: Arc::clone(&asked.ever),
            nodes: Arc::default(),
        };
        Self {
            sizes: Arc::clone(&self.sizes),
            boxes: anew(&self.boxes),
            contents: anew(&self.contents),
            wrap_widths: anew(&self.wrap_widths),
        }
    }

    fn read_changed(&self, sizes: &LaidSizes) -> Vec<NodeKey> {
        let mut changed = self.boxes.changed(&self.sizes.boxes, &sizes.boxes);
        changed.extend(self.contents.changed(&self.sizes.contents, &sizes.contents));
        changed.extend(self.wrap_widths.changed(&self.sizes.wrap_widths, &sizes.wrap_widths));
        changed
    }
}

impl ViewCx {
    pub(crate) fn laid_reads(&self) -> LaidReads {
        LaidReads {
            boxes: self.laid.boxes.is_ever(),
            contents: self.laid.contents.is_ever(),
            wrap_widths: self.laid.wrap_widths.is_ever(),
        }
    }

    /// A view read a box or a content size that is another in `sizes` than the view was built with.
    pub(crate) fn reads_other_viewports(&self, sizes: &LaidSizes) -> bool {
        !self.laid.read_changed(sizes).is_empty()
    }

    /// Replaces the laid out sizes and returns the nodes whose size a view read and is new, and whether it had none
    /// before; empty when nothing has to be built again.
    pub(crate) fn set_viewports(&mut self, sizes: LaidSizes) -> Vec<(NodeKey, bool)> {
        if *self.laid.sizes == sizes {
            return Vec::new();
        }
        let mut changed = self.laid.read_changed(&sizes);
        changed.sort_unstable();
        changed.dedup();
        let last = std::mem::replace(&mut self.laid.sizes, Arc::new(sizes));
        let known = |key: &NodeKey| {
            last.boxes.contains_key(key) || last.contents.contains_key(key) || last.wrap_widths.contains_key(key)
        };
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
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        self.laid.boxes.note(&key);
        self.laid.sizes.boxes.get(&key).copied()
    }

    /// How large the content of the scrolling node with this key was in the last layout: its box and what scrolls
    /// beyond it on each axis; `None` before the first layout. A view that reads it is built again when the content
    /// grows or shrinks (a dialog that shows dividers only while its body scrolls, a menu as tall as its items).
    pub fn content(&self, key: &str) -> Option<Size<f32>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        self.laid.contents.note(&key);
        self.laid.sizes.contents.get(&key).copied()
    }

    /// How large the node with this key was in the last layout, whatever node it is; `None` before the first layout
    /// after a build asked and for a key no node has. A view that reads it is built again when the size changes, so
    /// it can follow its own laid out size (a list item that puts its icons at the top once it is 80px high). A size
    /// that depends on what the view builds from it settles within a few layouts or stays where the last one left it.
    pub fn size(&self, key: &str) -> Option<Size<f32>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        self.laid.boxes.note(&key);
        let size = self.laid.sizes.boxes.get(&key).copied();
        self.ask_to_measure(key);
        size
    }

    /// How wide the node with this key was in the last layout before its box was rounded to whole pixels: the width
    /// its texts wrap in, which `wrapped_carets` and `part_boxes` take to find the lines that are painted. The width of
    /// `size` can be a fraction less and break a line earlier. Read like `size`, `None` when that is `None`.
    pub fn wrap_width(&self, key: &str) -> Option<f32> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        self.laid.wrap_widths.note(&key);
        let width = self.laid.sizes.wrap_widths.get(&key).copied();
        self.ask_to_measure(key);
        width
    }

    fn ask_to_measure(&self, key: NodeKey) {
        self.measured
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .asked
            .insert(key);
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
            wrap_widths: BTreeMap::new(),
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
    fn a_node_nobody_asked_about_has_no_view_built() {
        let mut cx = ViewCx::default();
        let _ = cx.viewport("other");
        assert!(cx.set_viewports(sizes(200.0, 100.0)).is_empty());
        assert_eq!(cx.viewport("list").map(|size| size.width), Some(200.0));
        assert!(!cx.set_viewports(sizes(300.0, 100.0)).is_empty());
        let mut next = cx.with_ui(&crate::UiStore::default(), &crate::Clock::default());
        assert!(next.laid_reads().boxes, "sizes are still collected");
        assert!(
            next.set_viewports(sizes(400.0, 100.0)).is_empty(),
            "the last build did not ask"
        );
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
