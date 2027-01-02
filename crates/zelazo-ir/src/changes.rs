//! Which nodes of a tree differ from the tree a frame before: what lets layout, validation and the scene keep their
//! answers for the rest.

use crate::{flags::first_true, node::Node};

/// What changed between two trees, node by node in pre-order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TreeChanges {
    /// The same tree.
    None,
    /// The same shape; `true` marks a node whose own fields differ.
    Nodes(Vec<bool>),
    /// The same nodes in the same order but for one run of them, which another run replaced.
    Spliced(Splice),
    /// Another shape, or nothing is known: whoever kept an answer about the old tree compares the trees itself.
    #[default]
    All,
}

/// Where two trees differ when their pre-orders share a start and an end: runs of nodes of the old tree gave way to
/// runs of the new one. A node outside the runs is the node it was, though it may sit under another parent or have
/// other children now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splice {
    runs: Vec<Run>,
    /// By place in the new tree: the node's own fields or its number of children differ, or it is new.
    pub changed: Vec<bool>,
}

/// `removed` nodes of the old tree from `at` on gave way to `inserted` nodes of the new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// Where the run starts in the old tree.
    pub at: usize,
    pub removed: usize,
    pub inserted: usize,
}

/// A run with where it starts in the new tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedRun {
    pub run: Run,
    pub new_at: usize,
}

impl PlacedRun {
    pub const fn old_end(self) -> usize {
        self.run.at + self.run.removed
    }

    pub const fn new_end(self) -> usize {
        self.new_at + self.run.inserted
    }
}

impl Splice {
    /// `None` unless the runs follow each other in pre-order with at least one node kept between two of them.
    pub fn new(runs: Vec<Run>, changed: Vec<bool>) -> Option<Self> {
        let apart = runs
            .windows(2)
            .all(|pair| matches!(pair, [first, second] if first.at + first.removed < second.at));
        apart.then_some(Self { runs, changed })
    }

    /// One run: what a subtree that came or went makes.
    pub fn single(at: usize, removed: usize, inserted: usize, changed: Vec<bool>) -> Self {
        Self {
            runs: vec![Run { at, removed, inserted }],
            changed,
        }
    }

    /// No node came or went, only parents have other children.
    pub fn regrouped(changed: Vec<bool>) -> Self {
        Self {
            runs: Vec::new(),
            changed,
        }
    }

    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// The runs in order, each with where it starts in the new tree.
    pub fn placed_runs(&self) -> impl Iterator<Item = PlacedRun> + '_ {
        self.runs.iter().scan((0, 0), |(removed, inserted), &run| {
            let new_at = run.at + *inserted - *removed;
            *removed += run.removed;
            *inserted += run.inserted;
            Some(PlacedRun { run, new_at })
        })
    }

    /// The first node that is not where it was: where the first run starts, the end of the new tree without one.
    pub fn at(&self) -> usize {
        self.runs.first().map_or(self.changed.len(), |run| run.at)
    }

    pub fn removed(&self) -> usize {
        self.runs.iter().map(|run| run.removed).sum()
    }

    pub fn inserted(&self) -> usize {
        self.runs.iter().map(|run| run.inserted).sum()
    }

    /// Where the node at `index` of the new tree was in the old one; `None` for an inserted node.
    pub fn before(&self, index: usize) -> Option<usize> {
        let (mut removed, mut inserted) = (0, 0);
        for placed in self.placed_runs() {
            if index < placed.new_at {
                break;
            }
            if index < placed.new_end() {
                return None;
            }
            removed += placed.run.removed;
            inserted += placed.run.inserted;
        }
        Some(index + removed - inserted)
    }

    /// Where the node at `index` of the old tree is in the new one; `None` for a removed node.
    pub fn after(&self, index: usize) -> Option<usize> {
        let (mut removed, mut inserted) = (0, 0);
        for run in &self.runs {
            if index < run.at {
                break;
            }
            if index < run.at + run.removed {
                return None;
            }
            removed += run.removed;
            inserted += run.inserted;
        }
        Some(index + inserted - removed)
    }
}

impl Node {
    /// Every field but the children is equal and there are as many children.
    pub fn same_content(&self, other: &Self) -> bool {
        let Self {
            key,
            role,
            kind,
            name,
            description,
            state,
            listens,
            layer,
            layout,
            style,
            cursor,
            ties,
            focusing,
            hold_ms,
            placement,
            overhangs,
            destructive,
            input_mode,
            max_chars,
            access_key,
            capitalize,
            pan,
            reveal_focus,
            view_margin,
            covered_above,
            children,
        } = self;
        *key == other.key
            && *kind == other.kind
            && children.len() == other.children.len()
            && *layout == other.layout
            && *style == other.style
            && *name == other.name
            && *state == other.state
            && *role == other.role
            && *listens == other.listens
            && *layer == other.layer
            && *cursor == other.cursor
            && *ties == other.ties
            && *focusing == other.focusing
            && *hold_ms == other.hold_ms
            && *placement == other.placement
            && *overhangs == other.overhangs
            && *destructive == other.destructive
            && *input_mode == other.input_mode
            && *max_chars == other.max_chars
            && *access_key == other.access_key
            && *capitalize == other.capitalize
            && *pan == other.pan
            && *reveal_focus == other.reveal_focus
            && *view_margin == other.view_margin
            && *covered_above == other.covered_above
            && *description == other.description
    }
}

impl TreeChanges {
    /// Compares `new` with `old`, node by node while they have the same shape.
    pub fn between(old: &Node, new: &Node) -> Self {
        let mut changed = Vec::new();
        let mut any = false;
        let mut stack = vec![(old, new)];
        while let Some((before, after)) = stack.pop() {
            if before.children.len() != after.children.len() {
                return Self::All;
            }
            let differs = !before.same_content(after);
            any |= differs;
            changed.push(differs);
            stack.extend(before.children.iter().zip(&after.children).rev());
        }
        if any { Self::Nodes(changed) } else { Self::None }
    }

    /// These changes followed by `later`: what differs between the first tree and the last.
    pub fn then(&mut self, later: Self) {
        match (&mut *self, later) {
            (_, Self::None) => {}
            (Self::None, later) => *self = later,
            (Self::Nodes(first), Self::Nodes(second)) if first.len() == second.len() => {
                for (first, second) in first.iter_mut().zip(second) {
                    *first |= second;
                }
            }
            _ => *self = Self::All,
        }
    }

    /// Whether the node `index` steps into the pre-order may differ.
    pub fn changed(&self, index: usize) -> bool {
        match self {
            Self::None => false,
            Self::Nodes(changed) => changed.get(index).copied().unwrap_or(true),
            Self::Spliced(_) | Self::All => true,
        }
    }

    pub fn is_none(&self) -> bool {
        *self == Self::None
    }

    pub fn is_all(&self) -> bool {
        *self == Self::All
    }

    pub fn splice(&self) -> Option<&Splice> {
        match self {
            Self::Spliced(splice) => Some(splice),
            _ => None,
        }
    }

    /// Which of a tree's `count` nodes to look at again; all of them when nothing is known or the count is another.
    pub fn marks(&self, count: usize) -> Marks<'_> {
        match self {
            Self::None => Marks::None,
            Self::Nodes(changed) if changed.len() == count => Marks::Some(changed),
            // A splice says which nodes are new, not that the rest sit where they sat.
            _ => Marks::Every,
        }
    }
}

/// The nodes of one tree that may differ from the tree before it.
#[derive(Clone, Copy, Debug)]
pub enum Marks<'a> {
    None,
    Some(&'a [bool]),
    /// Nothing is known: whoever asks compares every node itself, the shape of the tree included.
    Every,
}

impl Marks<'_> {
    pub fn changed(&self, index: usize) -> bool {
        match self {
            Self::None => false,
            Self::Some(changed) => changed.get(index).copied().unwrap_or(true),
            Self::Every => true,
        }
    }

    pub fn any(&self) -> bool {
        !matches!(self, Self::None)
    }

    /// The first index in `range` that [`Self::changed`] says yes to, or the end of the range.
    #[inline]
    pub fn next_changed(&self, range: std::ops::Range<usize>) -> usize {
        match self {
            Self::None => range.end.max(range.start),
            Self::Every => range.start,
            Self::Some(changed) => {
                let start = range.start;
                // Past the list every node counts as changed, so a search that runs off its end stops there.
                changed
                    .get(start..range.end.min(changed.len()))
                    .map_or(start, |changed| start + first_true(changed))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LayoutStyle, Role, Style};

    fn tree(title: &str) -> Node {
        Node::container("root").with_children([
            Node::text("title", title),
            Node::container("panel").child(Node::text("inside", "kept")),
        ])
    }

    #[test]
    fn only_the_nodes_whose_own_fields_differ_are_marked() {
        assert_eq!(TreeChanges::between(&tree("a"), &tree("a")), TreeChanges::None);
        let changes = TreeChanges::between(&tree("a"), &tree("b"));
        assert_eq!(changes, TreeChanges::Nodes(vec![false, true, false, false]));
        assert!(changes.changed(1) && !changes.changed(3));
        assert!(changes.changed(9), "a node beyond the tree counts as changed");
    }

    #[test]
    fn another_shape_voids_everything() {
        let mut longer = tree("a");
        longer.children.push(Node::text("more", "x"));
        assert_eq!(TreeChanges::between(&tree("a"), &longer), TreeChanges::All);
        let mut deeper = tree("a");
        deeper.children[1].children[0] = Node::container("inside").child(Node::text("leaf", "x"));
        assert_eq!(TreeChanges::between(&tree("a"), &deeper), TreeChanges::All);
    }

    #[test]
    fn every_field_of_a_node_counts() {
        let base = Node::new("n", Role::Button);
        let variants = [
            Node::new("m", Role::Button),
            Node::new("n", Role::Checkbox),
            Node::text("n", "text").role(Role::Button),
            base.clone().named("name"),
            base.clone().described("more"),
            base.clone().state(crate::State {
                disabled: true,
                ..crate::State::default()
            }),
            base.clone().listening(crate::EventKind::Press),
            base.clone().layer(crate::Layer::Popup),
            base.clone().layout(LayoutStyle {
                gap: 1.0,
                ..LayoutStyle::default()
            }),
            base.clone().style(Style {
                fill: Some("color.surface".into()),
                ..Style::default()
            }),
            base.clone().cursor(crate::Cursor::Pointer),
            Node {
                ties: Some(Box::new(crate::Ties {
                    forward_focus: Some("other".into()),
                    ..crate::Ties::default()
                })),
                ..base.clone()
            },
        ];
        for variant in variants {
            assert!(!base.same_content(&variant), "{variant:?}");
            assert!(variant.same_content(&variant.clone()));
        }
    }

    #[test]
    fn changes_add_up_over_frames() {
        let mut changes = TreeChanges::None;
        changes.then(TreeChanges::Nodes(vec![true, false, false]));
        changes.then(TreeChanges::None);
        changes.then(TreeChanges::Nodes(vec![false, false, true]));
        assert_eq!(changes, TreeChanges::Nodes(vec![true, false, true]));
        assert!(changes.marks(3).changed(0) && !changes.marks(3).changed(1));
        assert!(
            changes.marks(4).changed(1),
            "marks of a tree of another size say nothing"
        );
        changes.then(TreeChanges::Nodes(vec![true]));
        assert_eq!(changes, TreeChanges::All);
        changes.then(TreeChanges::None);
        assert!(changes.is_all());
        let splice = Splice::single(2, 1, 3, vec![false, false, true, true, true, false]);
        assert_eq!(
            (0..6).map(|index| splice.before(index)).collect::<Vec<_>>(),
            [Some(0), Some(1), None, None, None, Some(3)]
        );
        assert_eq!(
            (0..4).map(|index| splice.after(index)).collect::<Vec<_>>(),
            [Some(0), Some(1), None, Some(5)]
        );
        let mut spliced = TreeChanges::None;
        spliced.then(TreeChanges::Spliced(splice.clone()));
        assert_eq!(spliced.splice(), Some(&splice));
        assert!(
            spliced.marks(6).changed(0),
            "a splice does not say the nodes sit where they sat"
        );
        spliced.then(TreeChanges::Nodes(vec![false; 6]));
        assert!(spliced.is_all(), "what follows a splice is not followed node by node");
        assert!(!TreeChanges::None.marks(7).any() && !TreeChanges::None.marks(7).changed(3));
        assert!(TreeChanges::All.marks(7).changed(3));
    }

    #[test]
    fn a_window_that_moved_on_is_two_runs() {
        // Old: a b [c d] e f g h, new: a b e f g h [i j k]: two rows went at the top, three came at the bottom.
        let runs = vec![
            Run {
                at: 2,
                removed: 2,
                inserted: 0,
            },
            Run {
                at: 8,
                removed: 0,
                inserted: 3,
            },
        ];
        let splice = Splice::new(runs, vec![false; 9]).unwrap();
        assert_eq!((splice.at(), splice.removed(), splice.inserted()), (2, 2, 3));
        assert_eq!(
            (0..9).map(|index| splice.before(index)).collect::<Vec<_>>(),
            [Some(0), Some(1), Some(4), Some(5), Some(6), Some(7), None, None, None]
        );
        assert_eq!(
            (0..8).map(|index| splice.after(index)).collect::<Vec<_>>(),
            [Some(0), Some(1), None, None, Some(2), Some(3), Some(4), Some(5)]
        );
        let placed: Vec<usize> = splice.placed_runs().map(|placed| placed.new_at).collect();
        assert_eq!(placed, [2, 6]);
        let touching = vec![
            Run {
                at: 2,
                removed: 2,
                inserted: 0,
            },
            Run {
                at: 4,
                removed: 0,
                inserted: 1,
            },
        ];
        assert!(
            Splice::new(touching, Vec::new()).is_none(),
            "runs that touch are one run"
        );
    }

    #[test]
    fn the_next_changed_node_is_the_first_one_changed_would_say_yes_to() {
        let mut seed = 0x9e37_79b9_u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for _ in 0..200 {
            let len = (next() % 300) as usize;
            let sparse = next() % 4 == 0;
            let list: Vec<bool> = (0..len).map(|_| next() % if sparse { 97 } else { 5 } == 0).collect();
            let start = (next() as usize) % (len + 2);
            let end = (start + (next() as usize) % (len + 3)).max(start);
            for marks in [Marks::None, Marks::Some(&list), Marks::Every] {
                let expected = (start..end).find(|&index| marks.changed(index)).unwrap_or(end);
                assert_eq!(
                    marks.next_changed(start..end),
                    expected,
                    "{marks:?} {start}..{end} of {len}"
                );
            }
        }
    }
}
