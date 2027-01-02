//! What a frame leaves behind so the next one answers only for what changed, and how the frame finds what did.

use zelazo_ir::{
    Code, Diagnostic, Diagnostics, KeyUniqueness, MAX_DEPTH, Marks, Node, NodeKey, Role, TreeChanges, set_indices,
    validate_changed, validate_tree_with,
};
use zelazo_layout::Layout;
use zelazo_scene::SceneMemory;

/// What a frame leaves behind so the next one answers only for what changed.
#[derive(Default)]
pub(crate) struct FrameMemory {
    pub layout: zelazo_layout::LayoutMemory,
    /// How the tree differs from the one the last finished frame was made of.
    pub unpainted: TreeChanges,
    /// The nodes the layouts made since the last finished frame placed again; `None` when any may sit elsewhere.
    pub replaced: Option<Vec<usize>>,
    /// The last validation of the tree found nothing.
    pub valid: bool,
    pub scene: SceneMemory,
    /// The text carets of the tree, by where they are in it.
    pub carets: Vec<(usize, NodeKey)>,
    /// The nodes that want to know whether they are in view, kept the same way.
    pub listening_for_view: Vec<(usize, NodeKey)>,
    /// Which of them were in view in the last frame, until they are told.
    pub seen: Vec<(NodeKey, bool)>,
    /// The nodes that float against an anchor, kept the same way, and which of them show.
    pub anchored: Vec<(usize, NodeKey)>,
    pub popups: crate::popup_sight::PopupSight,
    /// They are being told now: a frame made meanwhile tells nobody.
    pub telling_seen: bool,
    /// An update that heard of a scroll the last frame made may have changed the view that frame shows.
    pub changed_after: bool,
    /// Whether a node of the tree has a transform, found again only when the tree changed: a scrolled list hit-tests
    /// every frame and need not walk its tree for that.
    pub moves: Option<bool>,
    /// The move of the focus the last reveal was for (`Element::reveals_focus`, `UiStore::focus_moves`).
    pub revealed: u64,
    /// The field whose caret a key moved, until a frame brought it into sight.
    pub caret_watch: Option<crate::caret_sight::CaretWatch>,
    /// The list of the frame before the last, handed to the scene to build the next list in (see
    /// `SceneMemory::recycle`); by then nothing else holds it.
    pub spare_list: Option<std::sync::Arc<zelazo_scene::DisplayList>>,
    /// The list of a frame dropped since it was drawn (a resize, new fonts): what was on the screen until the next one.
    pub dropped_list: Option<std::sync::Arc<zelazo_scene::DisplayList>>,
    /// The list at the display's scale, when that is not 1.
    pub scaled: crate::scaled_list::ScaledList,
}

pub(crate) fn is_caret(node: &Node) -> bool {
    node.role == Role::Caret
}

/// The nodes `wanted` picks, by where they are in the tree.
pub(crate) fn nodes_of(sources: &[&Node], wanted: impl Fn(&Node) -> bool) -> Vec<(usize, NodeKey)> {
    let found = sources.iter().enumerate().filter(|(_, node)| wanted(node));
    found.map(|(index, node)| (index, node.key.clone())).collect()
}

/// Brings the nodes kept from `nodes_of` up to the tree in `sources`, reading only the marked nodes.
pub(crate) fn update_nodes(
    kept: &mut Vec<(usize, NodeKey)>,
    sources: &[&Node],
    marks: Marks<'_>,
    wanted: impl Fn(&Node) -> bool,
) {
    match marks {
        Marks::None => {}
        Marks::Every => *kept = nodes_of(sources, wanted),
        Marks::Some(changed) => {
            kept.retain(|(index, _)| changed.get(*index) == Some(&false));
            let found = set_indices(changed)
                .filter_map(|index| Some((index, *sources.get(index)?)))
                .filter(|(_, node)| wanted(node));
            kept.extend(found.map(|(index, node)| (index, node.key.clone())));
            kept.sort_unstable_by_key(|(index, _)| *index);
        }
    }
}

/// The nodes validation has to read: after a splice the ones it brought or changed, since every other node is what
/// it was, under a parent that is marked when it lost or gained children. Only how deep a node sits may change
/// unmarked, so a tree that reaches the depth limit is read whole.
pub(crate) fn validation_marks<'a>(changes: &'a TreeChanges, layout: &Layout) -> Marks<'a> {
    let nodes = layout.nodes();
    match changes.splice() {
        Some(splice)
            if splice.changed.len() == nodes.len() && nodes.iter().all(|node| node.path.depth() <= MAX_DEPTH) =>
        {
            Marks::Some(&splice.changed)
        }
        _ => changes.marks(nodes.len()),
    }
}

/// Checks the tree, or only what changed in it when the last frame's tree was clean; `valid` is whether it was.
pub(crate) fn validate(
    valid: &mut bool,
    sources: &[&Node],
    layout: &Layout,
    marks: Marks<'_>,
    checked: bool,
) -> Diagnostics {
    let uniqueness = if layout.has_unique_keys() {
        KeyUniqueness::Known
    } else {
        KeyUniqueness::Check
    };
    let Some(root) = sources.first() else {
        return Diagnostics::default();
    };
    let clean = *valid && uniqueness == KeyUniqueness::Known;
    if !clean || matches!(marks, Marks::Every) {
        let found = validate_tree_with(root, uniqueness);
        *valid = found.is_empty();
        return found;
    }
    let parent_of = |index: usize| layout.at(index).and_then(|node| node.parent);
    let mut found = validate_changed(sources, parent_of, marks);
    *valid = found.is_empty();
    if checked && found != validate_tree_with(root, uniqueness) {
        let message = "checking only the changed nodes found other problems than checking the whole tree";
        found.push(Diagnostic::new(Code::StaleMemory, message).hint("report the view that triggers it"));
    }
    found
}

/// A layout kept from the last frame must be the layout from scratch; every headless frame checks it, so a stale
/// answer is caught wherever it appears.
pub(crate) fn stale_layout(fresh: &Layout, kept: &Layout) -> Option<Diagnostic> {
    let order = |layout: &Layout| layout.paint_order().map(|node| node.index).collect::<Vec<_>>();
    let differing = fresh
        .nodes()
        .iter()
        .zip(kept.nodes())
        .position(|(fresh, kept)| fresh != kept);
    let same = fresh.nodes().len() == kept.nodes().len()
        && differing.is_none()
        && fresh.diagnostics == kept.diagnostics
        && order(fresh) == order(kept);
    if same {
        return None;
    }
    let message = match differing.and_then(|index| fresh.at(index)) {
        Some(node) => format!(
            "the layout kept from the last frame places {} elsewhere than a layout from scratch",
            node.path
        ),
        None => {
            "the layout kept from the last frame has other nodes, paint order or diagnostics than a layout from scratch"
                .to_owned()
        }
    };
    Some(
        Diagnostic::new(Code::StaleMemory, message)
            .hint("run with ZELAZO_LAYOUT_MEMORY=0 and report the view that triggers it"),
    )
}
