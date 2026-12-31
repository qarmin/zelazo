use std::collections::BTreeMap;

use taffy::{geometry::Size as TaffySize, style::AvailableSpace};
use zelazo_ir::{
    Code, Diagnostic, Diagnostics, MAX_DEPTH, Node, NodeKey, NodePath, Size, TreeChanges, WritingDirection,
};

pub(crate) use crate::geometry::Point;
use crate::{
    answers::Asked,
    measure::{Available, Measure},
    measure_key::as_measured,
    remember::{LayoutMemory, solve},
    result::Layout,
};

pub(crate) struct Flat<'a> {
    pub(crate) node: &'a Node,
    pub(crate) parent: Option<usize>,
    pub(crate) child_index: usize,
    pub(crate) depth: usize,
    /// The nearest node above that names a direction runs from the right.
    pub(crate) under_rtl: bool,
}

impl Flat<'_> {
    /// Whether its children run from the right; a leaf has none.
    pub(crate) fn runs_from_right(&self) -> bool {
        !self.node.kind.is_leaf_only() && runs_from_right(self.node, self.under_rtl)
    }
}

/// Whether what is inside of `node` runs from the right.
fn runs_from_right(node: &Node, under_rtl: bool) -> bool {
    node.style
        .effects
        .direction
        .map_or(under_rtl, |direction| direction == WritingDirection::Rtl)
}

#[derive(Clone, Copy)]
pub(crate) struct RawBox {
    pub(crate) location: Point,
    pub(crate) size: Size<f32>,
    pub(crate) max_scroll: Size<f32>,
    /// Which axes run from the far edge (a reversed row or column), so that `max_scroll` lies before the box.
    pub(crate) reversed: Size<bool>,
}

/// Lays out one window. Never panics and never returns an error: problems become diagnostics on the result.
pub fn layout_window(root: &Node, viewport: Size<f32>, measure: &dyn Measure) -> Layout {
    layout_window_scrolled(root, viewport, measure, &BTreeMap::new())
}

/// Like [`layout_window`], with the content of the nodes named in `scroll` moved up and left by their offset (x, y).
/// An offset is clamped to what the node can scroll, so an offset left over from a longer content cannot show nothing.
pub fn layout_window_scrolled(
    root: &Node,
    viewport: Size<f32>,
    measure: &dyn Measure,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
) -> Layout {
    let mut memory = LayoutMemory::default();
    layout_window_remembering(root, viewport, measure, scroll, 0, &TreeChanges::All, &mut memory)
}

/// A laid out tree with what laying it out found on the way.
pub struct Frame<'a> {
    pub layout: Layout,
    /// The tree in pre-order, as the layout indexes it.
    pub sources: Vec<&'a Node>,
    /// How the tree differs from the one the memory saw before; marks mean the shape stayed.
    pub changes: TreeChanges,
    /// The nodes whose place may differ from the one the layout before this one gave them (in no order, some
    /// twice); `None` when any may.
    pub placed: Option<Vec<usize>>,
}

/// Like [`layout_window_scrolled`], and what a frame leaves behind is kept in `memory`: the next frame of a tree of the
/// same shape computes only the nodes whose style or content changed. `epoch` stands for everything `measure` depends
/// on that is not in the tree (theme, fonts, the text engine): when it differs from the last call, nothing is reused.
/// `told` is what the caller knows about how `root` differs from the tree of the last call with this `memory`: a node
/// it leaves unmarked is not looked at again, and the rest are compared with a digest of what they were.
pub fn layout_window_remembering(
    root: &Node,
    viewport: Size<f32>,
    measure: &dyn Measure,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    epoch: u64,
    told: &TreeChanges,
    memory: &mut LayoutMemory,
) -> Layout {
    layout_frame(root, viewport, measure, scroll, epoch, told, memory).layout
}

/// [`layout_window_remembering`] that also hands back the tree in pre-order and what changed in it, for whoever
/// keeps more about the tree between frames than its layout.
pub fn layout_frame<'a>(
    root: &'a Node,
    viewport: Size<f32>,
    measure: &dyn Measure,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    epoch: u64,
    told: &TreeChanges,
    memory: &mut LayoutMemory,
) -> Frame<'a> {
    let (flat, read) = memory.flatten(root, told);
    let changes = memory.find_changes(told, (&flat, read));
    let layout = lay_out(&flat, viewport, measure, scroll, epoch, &changes, memory);
    Frame {
        layout,
        sources: flat.iter().map(|entry| entry.node).collect(),
        changes,
        placed: memory.take_placed_again(),
    }
}

fn lay_out(
    flat: &[Flat<'_>],
    viewport: Size<f32>,
    measure: &dyn Measure,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    epoch: u64,
    changes: &TreeChanges,
    memory: &mut LayoutMemory,
) -> Layout {
    let mut diagnostics = Diagnostics::default();
    // A failed frame leaves no boxes behind, so the next one starts from nothing.
    if let Err(problem) = check_viewport(viewport) {
        memory.forget_boxes();
        diagnostics.push(problem);
        return Layout::failed(diagnostics);
    }
    if let Some(problem) = check_depth(flat) {
        memory.forget_boxes();
        diagnostics.push(problem);
        return Layout::failed(diagnostics);
    }
    match solve(flat, viewport, measure, epoch, changes, memory) {
        Ok(solved) => {
            for &index in &solved.not_finite {
                let message = "a layout number is NaN or infinite, the node was laid out with the default style";
                diagnostics.push(
                    Diagnostic::new(Code::NonFiniteNumber, message)
                        .at(&path_of(flat, index))
                        .hint("check divisions by zero in the view"),
                );
            }
            memory.place(flat, &solved, changes, scroll, diagnostics)
        }
        Err(problem) => {
            memory.forget_boxes();
            diagnostics.push(problem);
            Layout::failed(diagnostics)
        }
    }
}

fn check_viewport(viewport: Size<f32>) -> Result<(), Diagnostic> {
    if viewport.width.is_finite() && viewport.height.is_finite() && viewport.width > 0.0 && viewport.height > 0.0 {
        return Ok(());
    }
    let message = format!(
        "the viewport {}x{} is empty, negative or not finite",
        viewport.width, viewport.height
    );
    Err(Diagnostic::new(Code::InvalidViewport, message).hint("pass the window's logical size in pixels"))
}

/// The tree in pre-order. `childless` says of a node, by its place, that it is known to have no children: such a
/// node is listed without being read, which for a leaf nothing else looks at saves fetching it from memory. `read`
/// sees every other node as it is read.
pub(crate) fn flatten<'a>(
    root: &'a Node,
    expected: usize,
    childless: impl Fn(usize) -> bool,
    mut read: impl FnMut(&'a Node),
) -> Vec<Flat<'a>> {
    let mut flat: Vec<Flat<'_>> = Vec::with_capacity(expected);
    flat.push(Flat {
        node: root,
        parent: None,
        child_index: 0,
        depth: 0,
        under_rtl: false,
    });
    // The children still to visit of each node on the path down to the one visited last.
    let mut path = Vec::new();
    if !childless(0) {
        read(root);
        path.push((0, runs_from_right(root, false), root.children.iter().enumerate()));
    }
    'walk: loop {
        let depth = path.len();
        let Some((parent, under_rtl, children)) = path.last_mut() else {
            break;
        };
        let (parent, under_rtl) = (Some(*parent), *under_rtl);
        for (child_index, node) in children.by_ref() {
            let index = flat.len();
            flat.push(Flat {
                node,
                parent,
                child_index,
                depth,
                under_rtl,
            });
            if !childless(index) {
                read(node);
                if !node.children.is_empty() {
                    path.push((
                        index,
                        runs_from_right(node, under_rtl),
                        node.children.iter().enumerate(),
                    ));
                    continue 'walk;
                }
            }
        }
        path.pop();
    }
    flat
}

fn check_depth(flat: &[Flat<'_>]) -> Option<Diagnostic> {
    let deepest = flat.iter().map(|entry| entry.depth).max().unwrap_or(0);
    (deepest > MAX_DEPTH).then(|| {
        let message = format!("the tree is nested {deepest} levels deep, the layout engine supports {MAX_DEPTH}");
        Diagnostic::new(Code::TreeTooDeep, message).hint("flatten the hierarchy before laying it out")
    })
}

/// The path of a node from the root, for the rare diagnostic about a node that has not been placed yet.
pub(crate) fn path_of(flat: &[Flat<'_>], index: usize) -> NodePath {
    let mut chain = Vec::new();
    let mut at = Some(index);
    while let Some(entry) = at.and_then(|index| flat.get(index)) {
        chain.push(entry);
        at = entry.parent;
    }
    let mut entries = chain.into_iter().rev();
    let mut path = entries.next().map_or_default(|root| NodePath::root(&root.node.key));
    for entry in entries {
        path.push(entry.node.key.clone(), entry.child_index);
    }
    path
}

pub(crate) fn measure_leaf(
    flat: &[Flat<'_>],
    context: Option<usize>,
    measure: &dyn Measure,
    asked: Asked,
) -> TaffySize<f32> {
    let Some((index, entry)) = context.and_then(|index| Some((index, flat.get(index)?))) else {
        return TaffySize::ZERO;
    };
    let completed = as_measured(flat, index, entry);
    let node = completed.as_ref().unwrap_or(entry.node);
    // A child as wide as the inside of a box narrower than its padding is asked about with less than nothing, and a
    // negative answer fails an assertion of taffy.
    let known = Size {
        width: asked.known.width.map(|width| width.max(0.0)),
        height: asked.known.height.map(|height| height.max(0.0)),
    };
    let available = Size {
        width: available(asked.space.width),
        height: available(asked.space.height),
    };
    if let (true, Available::Definite(width), Available::Definite(height)) =
        (asked.settled, available.width, available.height)
    {
        let size = measure.measure_settled(node, Size { width, height });
        return TaffySize {
            width: size.width,
            height: size.height,
        };
    }
    if asked.width_only {
        return TaffySize {
            width: measure.measure_width(node, known, available),
            height: 0.0,
        };
    }
    let size = measure.measure(node, known, available);
    TaffySize {
        width: size.width,
        height: size.height,
    }
}

fn available(space: AvailableSpace) -> Available {
    match space {
        AvailableSpace::Definite(value) => Available::Definite(value.max(0.0)),
        AvailableSpace::MinContent => Available::MinContent,
        AvailableSpace::MaxContent => Available::MaxContent,
    }
}

pub(crate) fn raw_box(layout: &taffy::Layout) -> RawBox {
    let reversed = layout.scrollable_overflow_rect.is_reversed();
    RawBox {
        location: Point {
            x: layout.location.x,
            y: layout.location.y,
        },
        size: Size {
            width: layout.size.width,
            height: layout.size.height,
        },
        max_scroll: Size {
            width: layout.scroll_width(),
            height: layout.scroll_height(),
        },
        reversed: Size {
            width: reversed.x,
            height: reversed.y,
        },
    }
}
