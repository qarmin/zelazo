//! What a frame leaves behind for the next one: the tree taffy solved, with what each node was laid out from. A node
//! whose style and content are the same is not computed again, and taffy computes only what is marked dirty.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rustc_hash::FxHasher;
use taffy::NodeId;
use taffy::geometry::Size as TaffySize;
use taffy::style::AvailableSpace;
use zelazo_ir::{
    Code, Diagnostic, Diagnostics, LayoutStyle, Marks, Node, NodeKey, Primitive, Size, TextContent, TreeChanges,
};

use crate::assemble::{Placed, Reuse, assemble};
use crate::changes::{Content, Contents};
use crate::convert::to_taffy;
use crate::engine::{Flat, RawBox, flatten, measure_leaf};
use crate::measure::Measure;
use crate::result::{Layout, LayoutStats};
use crate::shared::StylePool;
use crate::tree::Tree;

/// Where a node sits in the tree and whether it is a leaf: when any of it changes, the tree is built again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shape {
    pub(crate) parent: Option<usize>,
    children: usize,
    pub(crate) leaf: bool,
}

/// What the measuring of a leaf depends on, besides the style (see [`Measure`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeasureKey {
    /// A node that is not measured.
    Unmeasured,
    /// A measured text: its content and typography.
    Text(u64),
    /// Anything else that is measured: only the measuring knows what it reads, so it is asked again every frame
    /// unless [`Measure::answers_from_the_node`].
    Always,
}

pub(crate) struct Remembered {
    epoch: u64,
    viewport: Size<f32>,
    pub(crate) shapes: Vec<Shape>,
    /// What each node was solved with: its own style, or the default one when its numbers are not finite.
    pub(crate) styles: Vec<Rc<LayoutStyle>>,
    pub(crate) style_pool: StylePool<LayoutStyle>,
    pub(crate) keys: Vec<MeasureKey>,
    pub(crate) tree: Tree,
    pub(crate) ids: Vec<NodeId>,
    pub(crate) boxes: Vec<RawBox>,
    /// Which boxes the last solve changed.
    pub(crate) moved: Vec<bool>,
    /// The nodes solved with the default style, in pre-order.
    pub(crate) not_finite: Vec<usize>,
}

/// The state kept between the frames of one window; empty at first and after anything that cannot be reused.
#[derive(Default)]
pub struct LayoutMemory {
    kept: Option<Remembered>,
    placed: Option<Placed>,
    contents: Contents,
}

impl LayoutMemory {
    pub fn forget(&mut self) {
        self.forget_boxes();
        self.contents.clear();
    }

    /// Forgets what was solved and placed, but not the tree: what changed in the next one is still found.
    pub(crate) fn forget_boxes(&mut self) {
        self.kept = None;
        self.placed = None;
    }

    /// The nodes the last frame placed again or looked at, when it kept the rest where they were.
    pub(crate) fn take_placed_again(&mut self) -> Option<Vec<usize>> {
        self.placed.as_mut().and_then(|placed| placed.again.take())
    }

    /// Whether a node of the tree laid out last is drawn away from its box: found without reading the tree again.
    pub fn moves_any(&self) -> bool {
        self.contents.moves_any()
    }

    pub(crate) fn find_changes(
        &mut self,
        told: &TreeChanges,
        listed: (&[Flat<'_>], Option<Vec<Content>>),
    ) -> TreeChanges {
        crate::changes::find_changes(&mut self.contents, told, listed)
    }

    /// The tree in pre-order. A node `told` leaves unmarked has the children it had, so one that had none is not
    /// read to find that out; when the count does not come out as it was, `told` was not about this tree and
    /// every node is read, and taken in as content unless `told` names the nodes to compare: the walk fetches the
    /// node from memory, and comparing it later would fetch it again.
    pub(crate) fn flatten<'a>(&self, root: &'a Node, told: &TreeChanges) -> (Vec<Flat<'a>>, Option<Vec<Content>>) {
        let count = self.contents.len();
        let known = match told {
            TreeChanges::None => count > 0,
            TreeChanges::Nodes(changed) => count > 0 && changed.len() == count,
            TreeChanges::Spliced(_) | TreeChanges::All => false,
        };
        if known {
            let marks = told.marks(count);
            let childless = |index: usize| {
                !marks.changed(index) && self.contents.get(index).is_some_and(|content| content.children == 0)
            };
            let flat = flatten(root, count, childless, |_| ());
            if flat.len() == count {
                return (flat, None);
            }
        }
        // A splice already names the nodes to compare.
        if matches!(told, TreeChanges::Spliced(_)) {
            return (flatten(root, count, |_| false, |_| ()), None);
        }
        let mut read = Vec::with_capacity(count);
        let flat = flatten(root, count, |_| false, |node| read.push(Content::of(node)));
        (flat, Some(read))
    }

    /// Places the boxes of the last solve, keeping what `solved` says the last frame's placing is still good for.
    pub(crate) fn place(
        &mut self,
        flat: &[Flat<'_>],
        solved: &Solved,
        changes: &TreeChanges,
        scroll: &BTreeMap<NodeKey, (f64, f64)>,
        diagnostics: Diagnostics,
    ) -> Layout {
        let Some(kept) = self.kept.as_ref() else {
            return Layout::failed(diagnostics);
        };
        let stats = LayoutStats {
            nodes: flat.len(),
            measured_leaves: solved.measured_leaves,
            solved: solved.solved,
            placed: 0,
        };
        let from = match (solved.from, changes.splice()) {
            (From::Nothing, _) | (From::Spliced, None) => Reuse::Nothing,
            (From::Same, _) => Reuse::Same(changes.marks(flat.len())),
            (From::Spliced, Some(splice)) => Reuse::Spliced(splice),
        };
        assemble(
            flat,
            (&kept.boxes, &kept.moved),
            from,
            scroll,
            &mut self.placed,
            stats,
            diagnostics,
        )
    }
}

/// What the boxes were solved from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum From {
    Nothing,
    /// The kept tree, which had the shape of this one.
    Same,
    /// The kept tree after a run of its nodes was replaced.
    Spliced,
}

pub(crate) struct Solved {
    pub(crate) measured_leaves: usize,
    /// Boxes the solve worked out.
    pub(crate) solved: usize,
    pub(crate) from: From,
    /// Nodes solved with the default style because a number of their own is NaN or infinite.
    pub(crate) not_finite: Vec<usize>,
}

/// A node that is not marked has the children it had, so only a marked one can have turned into a leaf or back.
fn same_shapes(flat: &[Flat<'_>], shapes: &[Shape], marks: Marks<'_>) -> bool {
    if flat.len() != shapes.len() {
        return false;
    }
    let mut next = 0;
    loop {
        let index = marks.next_changed(next..flat.len());
        let (Some(entry), Some(shape)) = (flat.get(index), shapes.get(index)) else {
            return true;
        };
        if shape_of(entry) != *shape {
            return false;
        }
        next = index + 1;
    }
}

pub(crate) fn same_bits(a: &RawBox, b: &RawBox) -> bool {
    let bits = |raw: &RawBox| {
        [
            raw.location.x.to_bits(),
            raw.location.y.to_bits(),
            raw.size.width.to_bits(),
            raw.size.height.to_bits(),
            raw.max_scroll.width.to_bits(),
            raw.max_scroll.height.to_bits(),
        ]
    };
    bits(a) == bits(b)
}

pub(crate) fn shape_of(entry: &Flat<'_>) -> Shape {
    Shape {
        parent: entry.parent,
        children: entry.node.children.len(),
        leaf: entry.node.kind.is_leaf_only(),
    }
}

pub(crate) fn key_of(entry: &Flat<'_>) -> MeasureKey {
    match &entry.node.kind {
        Primitive::Container => MeasureKey::Unmeasured,
        Primitive::Text(content) => {
            let mut hasher = FxHasher::default();
            match content {
                TextContent::Literal(text) | TextContent::Message(text) => text.hash(&mut hasher),
                _ => "".hash(&mut hasher),
            }
            entry.node.style.typography.hash(&mut hasher);
            entry
                .node
                .style
                .effects
                .text
                .map(|text| text.overflow)
                .hash(&mut hasher);
            MeasureKey::Text(hasher.finish())
        }
        _ => MeasureKey::Always,
    }
}

pub(crate) fn taffy_style(index: usize, style: &LayoutStyle, viewport: Size<f32>) -> taffy::Style {
    to_taffy(style, (index == 0).then_some(viewport))
}

/// Solves the boxes into `memory`: from the tree it remembers when that has the shape of this one or can be
/// spliced into it, else from scratch.
pub(crate) fn solve(
    flat: &[Flat<'_>],
    viewport: Size<f32>,
    measure: &dyn Measure,
    epoch: u64,
    changes: &TreeChanges,
    memory: &mut LayoutMemory,
) -> Result<Solved, Diagnostic> {
    let marks = changes.marks(flat.len());
    let mut usable = memory
        .kept
        .as_mut()
        .filter(|kept| kept.epoch == epoch && kept.viewport == viewport);
    if let Some(kept) = usable.as_mut() {
        kept.moved.fill(false);
    }
    let from = match (usable, changes.splice()) {
        (Some(kept), Some(splice)) => match kept.splice(flat, splice, viewport) {
            Ok(()) => From::Spliced,
            Err(_) => From::Nothing,
        },
        (Some(kept), None) if same_shapes(flat, &kept.shapes, marks) => From::Same,
        _ => From::Nothing,
    };
    let mut not_finite = Vec::new();
    let mut measured_leaves = 0;
    match (from, changes.splice()) {
        (From::Same, _) => measured_leaves += update(flat, viewport, marks, measure, memory, &mut not_finite),
        (From::Spliced, Some(splice)) => {
            let changed = Marks::Some(&splice.changed);
            measured_leaves += update(flat, viewport, changed, measure, memory, &mut not_finite);
        }
        _ => memory.kept = Some(build(flat, viewport, epoch, &mut not_finite)),
    }
    let Some(kept) = memory.kept.as_mut() else {
        return Err(Diagnostic::new(Code::LayoutFailed, "the tree has no nodes"));
    };
    let root = kept
        .ids
        .first()
        .copied()
        .ok_or_else(|| Diagnostic::new(Code::LayoutFailed, "the tree has no nodes"))?;
    let available = TaffySize {
        width: AvailableSpace::Definite(viewport.width),
        height: AvailableSpace::Definite(viewport.height),
    };
    let Remembered {
        tree,
        ids,
        boxes,
        moved,
        ..
    } = kept;
    tree.solve(root, available, !measure.reads_available_height(), |index, asked| {
        measured_leaves += 1;
        measure_leaf(flat, index, measure, asked)
    });
    let solved = if from == From::Nothing {
        *boxes = ids.iter().map(|&id| tree.solved(id)).collect();
        *moved = vec![true; boxes.len()];
        boxes.len()
    } else {
        // Only what the solve wrote can be another box; a new node it did not reach keeps the box of a node not solved.
        let mut written = 0;
        for (index, before, now) in tree.written() {
            written += 1;
            if let (Some(kept_box), Some(moved)) = (boxes.get_mut(index), moved.get_mut(index)) {
                *moved |= !same_bits(&before, &now);
                *kept_box = now;
            }
        }
        written
    };
    Ok(Solved {
        measured_leaves,
        solved,
        from,
        not_finite,
    })
}

fn build(flat: &[Flat<'_>], viewport: Size<f32>, epoch: u64, not_finite: &mut Vec<usize>) -> Remembered {
    let default = LayoutStyle::default();
    let mut styles: Vec<Rc<LayoutStyle>> = Vec::with_capacity(flat.len());
    let mut style_pool = StylePool::default();
    let mut tree = Tree::with_capacity(flat.len());
    let mut ids: Vec<NodeId> = Vec::with_capacity(flat.len());
    // A parent comes before its children in pre-order, so each node finds its parent made.
    for (index, entry) in flat.iter().enumerate() {
        let style = if entry.node.layout.is_finite() {
            &entry.node.layout
        } else {
            not_finite.push(index);
            &default
        };
        let id = tree.add(
            taffy_style(index, style, viewport),
            entry.node.kind.is_leaf_only(),
            index,
        );
        // A leaf keeps no children: validation reports the ones it was given.
        let parent = entry.parent.and_then(|parent| flat.get(parent).zip(ids.get(parent)));
        if let Some((_, &parent)) = parent.filter(|(above, _)| !above.node.kind.is_leaf_only()) {
            tree.append_child(parent, id);
        }
        ids.push(id);
        styles.push(style_pool.share_clone(style));
    }
    Remembered {
        epoch,
        viewport,
        shapes: flat.iter().map(shape_of).collect(),
        styles,
        style_pool,
        keys: flat.iter().map(key_of).collect(),
        tree,
        ids,
        boxes: Vec::new(),
        moved: Vec::new(),
        not_finite: not_finite.clone(),
    }
}

/// Brings the kept tree up to the marked nodes of `flat` and says how many times it measured for that.
fn update(
    flat: &[Flat<'_>],
    viewport: Size<f32>,
    marks: Marks<'_>,
    measure: &dyn Measure,
    memory: &mut LayoutMemory,
    not_finite: &mut Vec<usize>,
) -> usize {
    let Some(kept) = memory.kept.as_mut() else {
        return 0;
    };
    let mut measured = 0;
    let from_the_node = measure.answers_from_the_node();
    let Remembered {
        tree,
        ids,
        styles: kept_styles,
        style_pool,
        keys: kept_keys,
        not_finite: kept_not_finite,
        ..
    } = kept;
    // An unmarked node that was not finite still is.
    not_finite.extend(kept_not_finite.iter().filter(|&&index| !marks.changed(index)));
    let default = LayoutStyle::default();
    let end = flat.len().min(ids.len()).min(kept_styles.len()).min(kept_keys.len());
    let mut next = 0;
    while next < end {
        // Only an unmarked node measured by what the node cannot tell needs a look.
        let index = if from_the_node {
            marks.next_changed(next..end)
        } else {
            next
        };
        next = index + 1;
        let (Some(entry), Some(&id), Some(kept_style), Some(kept_key)) = (
            flat.get(index),
            ids.get(index),
            kept_styles.get_mut(index),
            kept_keys.get_mut(index),
        ) else {
            break;
        };
        if !marks.changed(index) {
            if *kept_key == MeasureKey::Always && !from_the_node {
                tree.mark_dirty(id);
            }
            continue;
        }
        let own = &entry.node.layout;
        // A kept style is finite, so a style equal to it is too.
        if *own != **kept_style {
            let style = if own.is_finite() {
                own
            } else {
                not_finite.push(index);
                &default
            };
            if *style != **kept_style {
                tree.set_style(id, taffy_style(index, style, viewport));
                *kept_style = style_pool.share_clone(style);
            }
        }
        let key = key_of(entry);
        // A leaf that takes the room the one before it took (a counter going on, a clock, a turning arc of fixed
        // size) leaves every box as it is.
        let mut same_room = || {
            key != MeasureKey::Unmeasured
                && *kept_key != MeasureKey::Unmeasured
                && tree.answers_as_before(id, |asked| {
                    measured += 1;
                    measure_leaf(flat, Some(index), measure, asked)
                })
        };
        let unknown = key == MeasureKey::Always && !from_the_node;
        let may_differ = key != *kept_key || key == MeasureKey::Always;
        if unknown || (may_differ && !same_room()) {
            tree.mark_dirty(id);
        }
        *kept_key = key;
    }
    not_finite.sort_unstable();
    kept_not_finite.clone_from(not_finite);
    measured
}
