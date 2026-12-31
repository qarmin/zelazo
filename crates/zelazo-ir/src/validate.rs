use std::collections::{HashMap, HashSet, hash_map::Entry};

use rustc_hash::FxHashMap;

use crate::{
    changes::Marks,
    diagnostic::{Code, DataValue, Diagnostic, Diagnostics},
    document::{Document, FORMAT_VERSION, Window},
    flags::set_indices,
    key::{MAX_KEY_LEN, NodeKey, NodePath},
    node::{Node, Primitive},
    role::{NamePolicy, Role},
    state::Limits,
};

/// `serde_json` refuses to parse documents nested deeper than 128 levels; each node level costs two of them.
pub const MAX_DEPTH: usize = 48;

pub fn validate(document: &Document) -> Diagnostics {
    let mut out = Diagnostics::default();
    check_format(document, &mut out);
    check_windows(document, &mut out);
    for window in &document.windows {
        validate_window(window, &mut out);
    }
    out
}

fn check_format(document: &Document, out: &mut Diagnostics) {
    if document.format != FORMAT_VERSION {
        let message = format!(
            "document format {} is not the supported format {FORMAT_VERSION}",
            document.format
        );
        out.push(Diagnostic::new(Code::UnsupportedFormat, message));
    }
}

fn check_windows(document: &Document, out: &mut Diagnostics) {
    if document.windows.is_empty() {
        out.push(Diagnostic::new(Code::NoWindows, "the document has no windows").hint("add at least one window"));
    }
    let mut seen = HashSet::new();
    for window in &document.windows {
        if !seen.insert(window.id) {
            let message = format!("window id {} is used more than once", window.id.0);
            out.push(
                Diagnostic::new(Code::DuplicateWindow, message).with("window", DataValue::Int(window.id.0.into())),
            );
        }
    }
}

fn validate_window(window: &Window, out: &mut Diagnostics) {
    out.extend(validate_tree(&window.root));
}

/// Whether [`validate_tree_with`] looks for keys used twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyUniqueness {
    Check,
    /// The caller already knows every key of the tree is used once (a layout of the same tree indexes them anyway).
    Known,
}

/// The checks of one window's tree, without a document around it: what a view is checked with every frame.
pub fn validate_tree(root: &Node) -> Diagnostics {
    validate_tree_with(root, KeyUniqueness::Check)
}

pub fn validate_tree_with(root: &Node, uniqueness: KeyUniqueness) -> Diagnostics {
    let mut out = Diagnostics::default();
    // Where each key was first seen, by visiting order: a path for every node would be copied every frame for the
    // rare duplicate, so the paths of first uses are found again only when there is one.
    let mut keys: Option<FxHashMap<&NodeKey, usize>> = (uniqueness == KeyUniqueness::Check)
        .then(|| FxHashMap::with_capacity_and_hasher(root.count(), Default::default()));
    let mut duplicates: Vec<(usize, NodePath)> = Vec::new();
    let mut order = 0;
    root.visit_indexed(|node, idx| {
        let path = || root.path_at(idx).unwrap_or_else(|| NodePath::root(&root.key));
        let at = At {
            path: &path,
            depth: idx.len(),
            within: &|roles| roles_above(root, idx).any(|role| roles.contains(&role)),
        };
        check_key(node, &at, &mut out);
        if let Some(keys) = &mut keys {
            check_unique(node, &at, (order, keys, &mut duplicates));
        }
        check_leaf(node, &at, &mut out);
        check_accessibility(node, &at, &mut out);
        check_numbers(node, &at, &mut out);
        check_depth(&at, &mut out);
        order += 1;
    });
    if !duplicates.is_empty() {
        let mut firsts: HashMap<usize, NodePath> = HashMap::new();
        let mut order = 0;
        root.visit(|_, path| {
            if duplicates.iter().any(|(first, _)| *first == order) {
                firsts.insert(order, path.clone());
            }
            order += 1;
        });
        for (first, path) in duplicates {
            let key = path.keys().last().map_or("", |key| key.as_str());
            let message = format!(
                "key {key:?} is already used by the node at {}",
                firsts.get(&first).map_or_else(String::new, ToString::to_string)
            );
            let hint = "keys are unique inside a window; build list item keys from the item id";
            out.push(Diagnostic::new(Code::DuplicateKey, message).at(&path).hint(hint));
        }
    }
    out
}

/// What [`validate_tree_with`] finds in a tree that had nothing to report a frame ago and whose keys are known to be
/// unique: only a marked node, or one above it (whose name may come from the text below), can have gone wrong.
/// `sources` is the tree in pre-order and `parent_of` the index of each node's parent in it.
pub fn validate_changed(
    sources: &[&Node],
    parent_of: impl Fn(usize) -> Option<usize>,
    marks: Marks<'_>,
) -> Diagnostics {
    let mut out = Diagnostics::default();
    if !marks.any() {
        return out;
    }
    let mut needed = match marks {
        Marks::Some(changed) => changed.get(..sources.len()).unwrap_or(changed).to_vec(),
        Marks::None | Marks::Every => Vec::new(),
    };
    needed.resize(sources.len(), true);
    if let Marks::Some(changed) = marks {
        let changed = changed.get(..sources.len()).unwrap_or(changed);
        // A marked node marks everything above it, and a node past the marks counts as changed. A walk up stops at
        // a node already marked, which a walk up starts from or passed on its way to the root.
        for index in set_indices(changed).chain(changed.len()..sources.len()) {
            let mut at = index;
            while let Some(parent) = parent_of(at)
                && let Some(slot) = needed.get_mut(parent)
                && !*slot
            {
                *slot = true;
                at = parent;
            }
        }
    }
    // What stood in its place a frame ago may not any more, though only something above it changed.
    for (index, node) in sources.iter().enumerate() {
        if !in_place(node, &|roles| within(sources, &parent_of, index, roles))
            && let Some(slot) = needed.get_mut(index)
        {
            *slot = true;
        }
    }
    let chain = |index: usize| {
        let mut chain: Vec<usize> = std::iter::successors(Some(index), |&index| parent_of(index)).collect();
        chain.reverse();
        chain
    };
    for index in set_indices(&needed) {
        let Some(node) = sources.get(index) else {
            continue;
        };
        let path = || path_along(sources, &chain(index));
        let at = At {
            path: &path,
            depth: std::iter::successors(parent_of(index), |&index| parent_of(index)).count(),
            within: &|roles| within(sources, &parent_of, index, roles),
        };
        check_key(node, &at, &mut out);
        check_leaf(node, &at, &mut out);
        check_accessibility(node, &at, &mut out);
        check_numbers(node, &at, &mut out);
        check_depth(&at, &mut out);
    }
    out
}

/// The roles of the nodes from the root down to the parent of the node at `idx`.
fn roles_above<'a>(root: &'a Node, idx: &'a [u32]) -> impl Iterator<Item = Role> + 'a {
    idx.iter().scan(root, |above, &at| {
        let role = above.role;
        *above = above.children.get(usize::try_from(at).ok()?)?;
        Some(role)
    })
}

fn within(sources: &[&Node], parent_of: impl Fn(usize) -> Option<usize>, index: usize, roles: &[Role]) -> bool {
    std::iter::successors(parent_of(index), |&index| parent_of(index))
        .filter_map(|index| sources.get(index))
        .any(|node| roles.contains(&node.role))
}

fn in_place(node: &Node, within: &dyn Fn(&[Role]) -> bool) -> bool {
    let containers = node.role.containers();
    containers.is_empty() || within(containers)
}

/// The path of the last node of `chain`, which lists the pre-order index of every node from the root down to it.
fn path_along(sources: &[&Node], chain: &[usize]) -> NodePath {
    let mut nodes = chain.iter().filter_map(|&index| sources.get(index));
    let Some(mut above) = nodes.next() else {
        return NodePath::default();
    };
    let mut path = NodePath::root(&above.key);
    for node in nodes {
        let position = above.children.iter().position(|child| std::ptr::eq(child, *node));
        path.push(node.key.clone(), position.unwrap_or(usize::MAX));
        above = node;
    }
    path
}

/// Where a node is; its path is built only for a diagnostic, so a clean tree never clones a key.
struct At<'a> {
    path: &'a dyn Fn() -> NodePath,
    depth: usize,
    /// Whether one of the roles is above the node.
    within: &'a dyn Fn(&[Role]) -> bool,
}

impl At<'_> {
    fn path(&self) -> NodePath {
        (self.path)()
    }
}

type KeySeen<'a, 'b> = (
    usize,
    &'b mut FxHashMap<&'a NodeKey, usize>,
    &'b mut Vec<(usize, NodePath)>,
);

fn check_key(node: &Node, at: &At<'_>, out: &mut Diagnostics) {
    if !node.key.is_valid() {
        let message = format!(
            "key {:?} is empty, longer than {MAX_KEY_LEN} bytes or uses characters outside [A-Za-z0-9_.:-]",
            node.key.as_str()
        );
        out.push(
            Diagnostic::new(Code::InvalidKey, message)
                .at(&at.path())
                .hint("use a short stable id such as `save_button`, and `key_part(name)` for a name from the data (a file, a person)"),
        );
    }
}

fn check_unique<'a>(node: &'a Node, at: &At<'_>, (order, seen, duplicates): KeySeen<'a, '_>) {
    match seen.entry(&node.key) {
        Entry::Occupied(first) => duplicates.push((*first.get(), at.path())),
        Entry::Vacant(slot) => {
            slot.insert(order);
        }
    }
}

fn check_leaf(node: &Node, at: &At<'_>, out: &mut Diagnostics) {
    if node.kind.is_leaf_only() && !node.children.is_empty() {
        let message = format!(
            "a {} node has {} children but cannot contain any",
            kind_name(&node.kind),
            node.children.len()
        );
        out.push(
            Diagnostic::new(Code::LeafHasChildren, message)
                .at(&at.path())
                .hint("wrap the node and its children in a container"),
        );
    }
}

fn check_accessibility(node: &Node, at: &At<'_>, out: &mut Diagnostics) {
    let policy = node.role.name_policy();
    if policy != NamePolicy::NotNeeded && !has_name(node, policy) {
        let message = format!("a {} has no accessible name", node.role.as_str());
        let hint = match policy {
            NamePolicy::FromContentOrExplicit => "give it a text child or call `.named(..)`",
            _ => "call `.named(..)`",
        };
        let diagnostic = Diagnostic::new(Code::MissingName, message).at(&at.path()).hint(hint);
        out.push(diagnostic.with("role", DataValue::Text(node.role.as_str().to_owned())));
    }
    if !in_place(node, at.within) {
        let containers = node.role.containers().iter().map(|role| role.as_str());
        let holders = containers.collect::<Vec<_>>().join(" or a ");
        let message = format!("a {} has no {holders} above it", node.role.as_str());
        let hint = format!("put it into a {holders}, or give it a role that stands alone, such as `group` or `button`");
        let diagnostic = Diagnostic::new(Code::RoleOutOfPlace, message).at(&at.path()).hint(hint);
        out.push(diagnostic.with("role", DataValue::Text(node.role.as_str().to_owned())));
    }
    if node.role.needs_checked() && node.state.checked.is_none() {
        let message = format!("a {} must declare whether it is checked", node.role.as_str());
        out.push(
            Diagnostic::new(Code::MissingChecked, message)
                .at(&at.path())
                .hint("set `State::checked`"),
        );
    }
    // A busy progress bar without a value is an indeterminate one.
    let indeterminate = node.role == Role::ProgressBar && node.state.busy;
    if node.role.needs_value() && node.state.value.is_none() && !indeterminate {
        let message = format!("a {} must declare its value", node.role.as_str());
        out.push(
            Diagnostic::new(Code::MissingValue, message)
                .at(&at.path())
                .hint("set `State::value`"),
        );
    }
}

fn check_limits(limits: &Limits, at: &At<'_>, out: &mut Diagnostics) {
    if limits.numbers().into_iter().flatten().any(|number| !number.is_finite()) {
        out.push(
            Diagnostic::new(Code::NonFiniteNumber, "a limit of the node value is NaN or infinite")
                .at(&at.path())
                .hint("leave the limit out (`None`) where the value has no end; `Limits::new` does"),
        );
    }
    if let (Some(min), Some(max)) = (limits.min, limits.max)
        && min > max
    {
        out.push(
            Diagnostic::new(
                Code::OutOfRange,
                format!("the least value {min} is above the greatest {max}"),
            )
            .at(&at.path())
            .hint("swap the ends of the range"),
        );
    }
}

fn check_numbers(node: &Node, at: &At<'_>, out: &mut Diagnostics) {
    if !node.layout.is_finite() {
        let message = "a layout number is NaN or infinite";
        out.push(
            Diagnostic::new(Code::NonFiniteNumber, message)
                .at(&at.path())
                .hint("check divisions by zero in the view"),
        );
    }
    if node.state.value.as_ref().is_some_and(|value| !value.is_finite()) {
        let message = "the node value is NaN or infinite";
        out.push(
            Diagnostic::new(Code::NonFiniteNumber, message)
                .at(&at.path())
                .hint("clamp the value before it reaches the view"),
        );
    }
    if let Some(limits) = node.state.limits() {
        check_limits(limits, at, out);
    }
    if let Some(percent) = node.style.effects.opacity.filter(|percent| *percent > 100) {
        out.push(
            Diagnostic::new(Code::OutOfRange, format!("opacity {percent} is more than 100 percent"))
                .at(&at.path())
                .hint("opacity is a percent from 0 (invisible) to 100 (as it is)"),
        );
    }
    if let Some(width) = node
        .style
        .effects
        .border_width
        .filter(|width| !(width.0 >= 0.0 && width.0.is_finite()))
    {
        out.push(
            Diagnostic::new(Code::OutOfRange, format!("a border {} wide cannot be drawn", width.0))
                .at(&at.path())
                .hint("give the width of the border in pixels, zero or more"),
        );
    }
    if let Primitive::Gradient(gradient) = &node.kind
        && gradient.angle.is_some_and(|angle| !angle.is_finite())
    {
        out.push(
            Diagnostic::new(Code::NonFiniteNumber, "the angle of a gradient is NaN or infinite")
                .at(&at.path())
                .hint("give the angle in degrees, 0 is left to right"),
        );
    }
    if let Primitive::Polyline(line) = &node.kind
        && !line.is_finite()
    {
        out.push(
            Diagnostic::new(
                Code::NonFiniteNumber,
                "a point or the width of a polyline is NaN or infinite",
            )
            .at(&at.path())
            .hint("leave out points of a series that have no value instead of passing NaN"),
        );
    }
}

fn check_depth(at: &At<'_>, out: &mut Diagnostics) {
    if at.depth == MAX_DEPTH + 1 {
        let message = format!("the tree is nested deeper than {MAX_DEPTH} levels");
        out.push(
            Diagnostic::new(Code::TreeTooDeep, message)
                .at(&at.path())
                .hint("flatten the hierarchy or split it into windows"),
        );
    }
}

fn has_name(node: &Node, policy: NamePolicy) -> bool {
    let explicit = node.name.as_ref().is_some_and(|name| !name.is_blank());
    explicit || (policy == NamePolicy::FromContentOrExplicit && has_text(node))
}

/// The node's own text or one of its descendants': what a screen reader reads as the name of a link or a button.
fn has_text(node: &Node) -> bool {
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        match &current.kind {
            Primitive::Text(text) if !text.is_blank() => return true,
            _ => stack.extend(current.children.iter()),
        }
    }
    false
}

fn kind_name(kind: &Primitive) -> &'static str {
    match kind {
        Primitive::Container => "container",
        Primitive::Text(_) => "text",
        Primitive::Image(_) => "image",
        Primitive::Video(_) => "video",
        Primitive::Canvas(_) => "canvas",
        Primitive::Polyline(_) => "polyline",
        Primitive::Gradient(_) => "gradient",
    }
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;
