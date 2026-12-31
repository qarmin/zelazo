//! The tree taffy's algorithms run on. It keeps the solved boxes itself and notes every box an algorithm writes, so
//! a frame reads only the boxes that were solved again instead of asking for the box of every node.

use std::rc::Rc;

use taffy::{
    AvailableSpace, BlockContext, Cache, CacheTree, ClearState, DetailedGridInfo, DetailedLayoutInfo, Display, Layout,
    LayoutContainingBlock, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree, NodeId, RequestedAxis,
    RunMode, Size, Style, TraversePartialTree, compute_block_layout, compute_cached_layout, compute_flexbox_layout,
    compute_grid_layout, compute_hidden_layout, compute_leaf_layout, compute_oof_layout, compute_root_layout,
};

use crate::{
    answers::{Answers, Asked, Recent, fixed_room, settled},
    engine::{RawBox, raw_box},
    shared::StylePool,
};

/// Nodes by slot: a node keeps its slot for as long as it is in the tree, wherever it moves in the pre-order.
pub(crate) struct Tree {
    styles: Vec<Rc<Style>>,
    pool: StylePool<Style>,
    caches: Vec<Cache>,
    children: Vec<Vec<NodeId>>,
    parents: Vec<Option<NodeId>>,
    /// The node is sized by what it shows, not by children.
    measured: Vec<bool>,
    answers: Vec<Answers>,
    recent: Vec<Recent>,
    boxes: Vec<RawBox>,
    details: Vec<DetailedLayoutInfo>,
    /// Where in the pre-order the node is now.
    index_of: Vec<usize>,
    /// The solve that last wrote the node's box.
    stamps: Vec<u32>,
    solve: u32,
    /// The slots the running or last solve wrote a box of, with the box each had before.
    written: Vec<(usize, RawBox)>,
    free: Vec<usize>,
    /// What a node that is not in the tree answers with.
    no_style: Style,
    no_details: DetailedLayoutInfo,
}

mod containers;
mod content;

fn slot(id: NodeId) -> usize {
    usize::from(id)
}

impl Tree {
    pub(crate) fn with_capacity(nodes: usize) -> Self {
        Self {
            styles: Vec::with_capacity(nodes),
            pool: StylePool::default(),
            caches: Vec::with_capacity(nodes),
            children: Vec::with_capacity(nodes),
            parents: Vec::with_capacity(nodes),
            measured: Vec::with_capacity(nodes),
            answers: Vec::with_capacity(nodes),
            recent: Vec::with_capacity(nodes),
            boxes: Vec::with_capacity(nodes),
            details: Vec::with_capacity(nodes),
            index_of: Vec::with_capacity(nodes),
            stamps: Vec::with_capacity(nodes),
            solve: 0,
            written: Vec::new(),
            free: Vec::new(),
            no_style: Style::DEFAULT,
            no_details: DetailedLayoutInfo::None,
        }
    }

    /// A node under no parent, at `index` of the pre-order.
    pub(crate) fn add(&mut self, style: Style, measured: bool, index: usize) -> NodeId {
        let style = self.pool.share(style);
        let unsolved = raw_box(&Layout::new());
        if let Some(slot) = self.free.pop() {
            let places = (
                self.styles.get_mut(slot),
                self.caches.get_mut(slot),
                self.measured.get_mut(slot),
                self.boxes.get_mut(slot),
                self.index_of.get_mut(slot),
            );
            if let (Some(kept_style), Some(cache), Some(kept_measured), Some(kept_box), Some(kept_index)) = places {
                *kept_style = style;
                *cache = Cache::new();
                *kept_measured = measured;
                *kept_box = unsolved;
                *kept_index = index;
            }
            if let Some(answers) = self.answers.get_mut(slot) {
                answers.clear();
            }
            return NodeId::from(slot);
        }
        self.styles.push(style);
        self.caches.push(Cache::new());
        self.children.push(Vec::new());
        self.parents.push(None);
        self.measured.push(measured);
        self.answers.push(Answers::default());
        self.recent.push(Recent::default());
        self.boxes.push(unsolved);
        self.details.push(DetailedLayoutInfo::None);
        self.index_of.push(index);
        self.stamps.push(0);
        NodeId::from(self.styles.len() - 1)
    }

    /// Puts `child`, which has no parent, behind the children of `parent`.
    pub(crate) fn append_child(&mut self, parent: NodeId, child: NodeId) {
        if let (Some(children), Some(above)) = (self.children.get_mut(slot(parent)), self.parents.get_mut(slot(child)))
        {
            children.push(child);
            *above = Some(parent);
        }
    }

    pub(crate) fn remove(&mut self, node: NodeId) {
        let at = slot(node);
        if let Some(parent) = self.parents.get(at).copied().flatten() {
            if let Some(siblings) = self.children.get_mut(slot(parent)) {
                siblings.retain(|sibling| *sibling != node);
            }
            self.mark_dirty(parent);
        }
        for child in self.children.get_mut(at).map_or_default(std::mem::take) {
            if let Some(above) = self.parents.get_mut(slot(child)) {
                *above = None;
            }
        }
        if let (Some(above), Some(details)) = (self.parents.get_mut(at), self.details.get_mut(at)) {
            *above = None;
            *details = DetailedLayoutInfo::None;
            self.free.push(at);
        }
    }

    pub(crate) fn set_children(&mut self, parent: NodeId, children: &[NodeId]) {
        let at = slot(parent);
        for child in self.children.get_mut(at).map_or_default(std::mem::take) {
            if let Some(above) = self.parents.get_mut(slot(child)) {
                *above = None;
            }
        }
        for &child in children {
            if let Some(before) = self.parents.get(slot(child)).copied().flatten() {
                if let Some(siblings) = self.children.get_mut(slot(before)) {
                    siblings.retain(|sibling| *sibling != child);
                }
                self.mark_dirty(before);
            }
            if let Some(above) = self.parents.get_mut(slot(child)) {
                *above = Some(parent);
            }
        }
        if let Some(list) = self.children.get_mut(at) {
            list.extend_from_slice(children);
        }
        self.mark_dirty(parent);
    }

    pub(crate) fn set_style(&mut self, node: NodeId, mut style: Style) {
        let inset = std::mem::replace(&mut style.inset, self.style(node).inset);
        let moved_only = style == *self.style(node);
        style.inset = inset;
        if let Some(kept) = self.styles.get_mut(slot(node)) {
            *kept = self.pool.share(style);
        }
        // Only the parent's algorithm reads a node's inset, and it hands the node its room again: the node's own
        // cached answers, keyed by that room, stay right (the rows of a virtual list move every frame).
        match self.parents.get(slot(node)).copied().flatten() {
            Some(parent) if moved_only => self.mark_dirty(parent),
            _ => self.mark_dirty(node),
        }
    }

    /// Whether the node, showing what `measure` answers for, takes the room it took in everything solved so far.
    pub(crate) fn answers_as_before(&self, node: NodeId, measure: impl FnMut(Asked) -> Size<f32>) -> bool {
        self.answers
            .get(slot(node))
            .is_some_and(|answers| answers.as_before(self.fixed_room(node), measure))
    }

    pub(crate) fn style(&self, node: NodeId) -> &Style {
        self.styles.get(slot(node)).map_or(&self.no_style, |style| style)
    }

    fn fixed_room(&self, node: NodeId) -> Size<Option<f32>> {
        match (self.style(node), self.boxes.get(slot(node))) {
            (style, Some(solved)) => fixed_room(style, solved.size),
            _ => Size::NONE,
        }
    }

    /// The node and everything above it is solved again.
    pub(crate) fn mark_dirty(&mut self, node: NodeId) {
        if let Some(answers) = self.answers.get_mut(slot(node)) {
            answers.clear();
        }
        let mut at = Some(node);
        while let Some(node) = at {
            let cleared = self.caches.get_mut(slot(node)).map(Cache::clear);
            if !matches!(cleared, Some(ClearState::Cleared)) {
                break;
            }
            at = self.parents.get(slot(node)).copied().flatten();
        }
    }

    pub(crate) fn set_index(&mut self, node: NodeId, index: usize) {
        if let Some(kept) = self.index_of.get_mut(slot(node)) {
            *kept = index;
        }
    }

    /// The node is not under the root any more: it has the box of a node that was never solved.
    pub(crate) fn unsolve(&mut self, node: NodeId) -> RawBox {
        let unsolved = raw_box(&Layout::new());
        if let (Some(kept), Some(cache)) = (self.boxes.get_mut(slot(node)), self.caches.get_mut(slot(node))) {
            *kept = unsolved;
            // What is under it loses its boxes too, so a cached answer would bring only its own box back.
            cache.clear();
        }
        if let Some(answers) = self.answers.get_mut(slot(node)) {
            answers.clear();
        }
        unsolved
    }

    pub(crate) fn solved(&self, node: NodeId) -> RawBox {
        self.boxes
            .get(slot(node))
            .copied()
            .unwrap_or_else(|| raw_box(&Layout::new()))
    }

    /// Every box the last solve wrote: where the node is in the pre-order, the box it had and the box it has.
    pub(crate) fn written(&self) -> impl Iterator<Item = (usize, RawBox, RawBox)> {
        self.written.iter().filter_map(|&(slot, before)| {
            let index = self.index_of.get(slot).copied()?;
            Some((index, before, self.boxes.get(slot).copied()?))
        })
    }

    /// Solves what is dirty; `measure` sizes a measured node by its place in the pre-order. When `height_free`,
    /// its answer does not depend on the height available, unless the box is settled.
    pub(crate) fn solve(
        &mut self,
        root: NodeId,
        available: Size<AvailableSpace>,
        height_free: bool,
        measure: impl FnMut(Option<usize>, Asked) -> Size<f32>,
    ) {
        self.solve = self.solve.wrapping_add(1);
        if self.solve == 0 {
            self.stamps.fill(0);
            self.recent.iter_mut().for_each(Recent::forget);
            self.solve = 1;
        }
        self.written.clear();
        let mut solving = Solving {
            tree: self,
            height_free,
            measure,
        };
        compute_root_layout(&mut solving, root, available);
    }
}

struct Solving<'t, M> {
    tree: &'t mut Tree,
    height_free: bool,
    measure: M,
}

impl<M> Solving<'_, M>
where
    M: FnMut(Option<usize>, Asked) -> Size<f32>,
{
    /// What `TaffyTree` does for a child, for a block container and for any other.
    fn child_layout(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_context: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, node);
        }
        compute_cached_layout(self, node, inputs, |solving, node, inputs| {
            let at = slot(node);
            let display = solving.tree.styles.get(at).map_or(Display::None, |style| style.display);
            let has_children = solving
                .tree
                .children
                .get(at)
                .is_some_and(|children| !children.is_empty());
            let mut output = match (display, has_children) {
                (Display::None, _) => compute_hidden_layout(solving, node),
                (Display::Block, true) => compute_block_layout(solving, node, inputs, block_context),
                (Display::FlowRoot, true) => compute_block_layout(solving, node, inputs, None),
                (Display::Flex, true) => compute_flexbox_layout(solving, node, inputs),
                (Display::Grid, true) => compute_grid_layout(solving, node, inputs),
                (_, false) => {
                    let Solving {
                        tree,
                        height_free,
                        measure,
                    } = solving;
                    let style = tree.styles.get(at).map_or(&tree.no_style, |style| style);
                    let measured = tree.measured.get(at).copied().unwrap_or(false);
                    let index = tree.index_of.get(at).copied().filter(|_| measured);
                    let answers = &mut tree.answers;
                    let recent = &mut tree.recent;
                    let solve = tree.solve;
                    let width_only =
                        inputs.run_mode == RunMode::ComputeSize && inputs.axis == RequestedAxis::Horizontal;
                    let settled = settled(&inputs, style);
                    compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.0,
                        |known, mut space| {
                            if *height_free && !settled {
                                space.height = AvailableSpace::MaxContent;
                            }
                            let asked = Asked {
                                known,
                                space,
                                width_only,
                                settled,
                            };
                            let mut recent = recent.get_mut(at).filter(|_| measured);
                            if let Some(answer) = recent.as_mut().and_then(|recent| recent.recall(solve, &asked)) {
                                return answer;
                            }
                            let answer = measure(index, asked);
                            if let Some(recent) = recent {
                                recent.note(asked, answer);
                            }
                            if let Some(answers) = answers.get_mut(at).filter(|_| measured) {
                                answers.note(asked, answer);
                            }
                            answer
                        },
                    )
                }
            };
            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(solving, node, &mut output);
            }
            output
        })
    }
}

struct Children<'a>(std::slice::Iter<'a, NodeId>);

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        self.0.next().copied()
    }
}

impl<M> TraversePartialTree for Solving<'_, M> {
    type ChildIter<'a>
        = Children<'a>
    where
        Self: 'a;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        Children(
            self.tree
                .children
                .get(slot(parent))
                .map_or_default(Vec::as_slice)
                .iter(),
        )
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.tree.children.get(slot(parent)).map_or(0, Vec::len)
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        let children = self.tree.children.get(slot(parent));
        children
            .and_then(|children| children.get(index))
            .copied()
            .unwrap_or(parent)
    }
}

impl<M> LayoutPartialTree for Solving<'_, M>
where
    M: FnMut(Option<usize>, Asked) -> Size<f32>,
{
    type CoreContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type CustomIdent = String;

    fn get_core_container_style(&self, node: NodeId) -> &Style {
        self.tree.style(node)
    }

    fn set_unrounded_layout(&mut self, node: NodeId, layout: &Layout) {
        let at = slot(node);
        let tree = &mut *self.tree;
        if let (Some(kept), Some(stamp)) = (tree.boxes.get_mut(at), tree.stamps.get_mut(at)) {
            if *stamp != tree.solve {
                *stamp = tree.solve;
                tree.written.push((at, *kept));
            }
            *kept = raw_box(layout);
        }
    }

    fn compute_child_layout(&mut self, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
        self.child_layout(node, inputs, None)
    }
}

impl<M> LayoutContainingBlock for Solving<'_, M>
where
    M: FnMut(Option<usize>, Asked) -> Size<f32>,
{
    type OofItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_oof_item_style(&self, node: NodeId) -> &Style {
        self.tree.style(node)
    }

    // Only rounding reads the hoisted children, and the boxes are rounded when they are placed.
    fn clear_hoisted_children(&mut self, _node: NodeId) {}

    fn add_hoisted_children(&mut self, _node: NodeId, _hoisted: &[NodeId]) {}

    fn get_detailed_layout_info(&self, node: NodeId) -> &DetailedLayoutInfo {
        self.tree.details.get(slot(node)).unwrap_or(&self.tree.no_details)
    }
}

impl<M> CacheTree for Solving<'_, M> {
    fn cache_get(&self, node: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.tree.caches.get(slot(node))?.get(input)
    }

    fn cache_store(&mut self, node: NodeId, input: &LayoutInput, output: LayoutOutput) {
        if let Some(cache) = self.tree.caches.get_mut(slot(node)) {
            cache.store(input, output);
        }
    }

    fn cache_clear(&mut self, node: NodeId) {
        if let Some(cache) = self.tree.caches.get_mut(slot(node)) {
            cache.clear();
        }
    }
}

impl<M> LayoutGridContainer for Solving<'_, M>
where
    M: FnMut(Option<usize>, Asked) -> Size<f32>,
{
    type GridContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type GridItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_grid_container_style(&self, node: NodeId) -> &Style {
        self.get_core_container_style(node)
    }

    fn get_grid_child_style(&self, child: NodeId) -> &Style {
        self.get_core_container_style(child)
    }

    fn set_detailed_grid_info(&mut self, node: NodeId, details: DetailedGridInfo) {
        if let Some(kept) = self.tree.details.get_mut(slot(node)) {
            *kept = DetailedLayoutInfo::Grid(Box::new(details));
        }
    }
}
