use std::collections::BTreeSet;

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{TypeAhead, starts_with};

/// One visible row of a tree: the application's nodes flattened in display order, children only under an expanded
/// parent (see [`flatten_tree`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    /// Stable across expanding and collapsing: selection and expansion are kept by id.
    pub id: String,
    pub label: String,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
}

/// What the user did to a tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeInput {
    Select(usize),
    /// Expand or collapse the row: its disclosure mark was pressed, or Left, Right or Space asked for it.
    Toggle(usize),
    /// Enter on the row, or a double click.
    Activate(usize),
    /// A letter typed at this time of the application's clock: the next row whose label starts with what was typed.
    Letter {
        letter: char,
        at_ms: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeOutcome {
    Changed,
    Activated(String),
}

/// Expanded nodes and the selection by id, plus the request counter that scrolls the selected row into view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeState {
    pub expanded: BTreeSet<String>,
    pub selected: Option<String>,
    pub reveal: u64,
    /// The letters typed so far of a label.
    pub typing: TypeAhead,
}

impl TreeState {
    pub fn selected_row(&self, rows: &[TreeRow]) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        rows.iter().position(|row| &row.id == selected)
    }

    /// `rows` are the ones the input refers to: the rows the tree showed when it was built.
    pub fn apply(&mut self, input: TreeInput, rows: &[TreeRow]) -> TreeOutcome {
        match input {
            TreeInput::Select(index) => {
                if let Some(row) = rows.get(index) {
                    self.selected = Some(row.id.clone());
                    self.reveal += 1;
                }
                TreeOutcome::Changed
            }
            TreeInput::Letter { letter, at_ms } => {
                let current = self.selected_row(rows);
                let starts = |row: usize, typed: &str| rows.get(row).is_some_and(|row| starts_with(&row.label, typed));
                match self.typing.letter(letter, at_ms, rows.len(), current, starts) {
                    Some(row) => self.apply(TreeInput::Select(row), rows),
                    None => TreeOutcome::Changed,
                }
            }
            TreeInput::Toggle(index) => {
                let Some(row) = rows.get(index).filter(|row| row.has_children) else {
                    return TreeOutcome::Changed;
                };
                if !self.expanded.remove(&row.id) {
                    self.expanded.insert(row.id.clone());
                } else if self
                    .selected_row(rows)
                    .is_some_and(|selected| is_inside(rows, index, selected))
                {
                    // The selected row is about to disappear under its collapsed ancestor: select the ancestor.
                    self.selected = Some(row.id.clone());
                    self.reveal += 1;
                }
                TreeOutcome::Changed
            }
            TreeInput::Activate(index) => match rows.get(index) {
                Some(row) => {
                    self.selected = Some(row.id.clone());
                    TreeOutcome::Activated(row.id.clone())
                }
                None => TreeOutcome::Changed,
            },
        }
    }
}

/// Whether row `inner` is a descendant of row `outer`.
fn is_inside(rows: &[TreeRow], outer: usize, inner: usize) -> bool {
    let Some(depth) = rows.get(outer).map(|row| row.depth) else {
        return false;
    };
    inner > outer
        && rows
            .get(outer + 1..=inner)
            .is_some_and(|between| between.iter().all(|row| row.depth > depth))
}

/// The keys of a tree: Up and Down move, Right expands or goes to the first child, Left collapses or goes to the
/// parent, Space toggles, Enter activates. `None` leaves the key to its usual job.
pub fn tree_key(key: Key, rows: &[TreeRow], selected: Option<usize>, page: usize) -> Option<TreeInput> {
    TreeKeys::new(rows, selected).input(key, page)
}

/// The letter a key types, when it is not a chord.
pub(crate) fn typed_letter(key: Key, modifiers: Modifiers) -> Option<char> {
    match key {
        Key::Char(letter) if !modifiers.ctrl && !modifiers.is_command() => Some(letter),
        _ => None,
    }
}

/// What the keys of a tree need of its rows, so a handler keeps this instead of a copy of every row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TreeKeys {
    last: Option<usize>,
    selected: Option<SelectedRow>,
}

#[derive(Clone, Copy, Debug)]
struct SelectedRow {
    index: usize,
    has_children: bool,
    expanded: bool,
    parent: Option<usize>,
    /// The row below is its child; the children of an expanded row may still be on their way.
    has_child_below: bool,
}

impl TreeKeys {
    pub(crate) fn new(rows: &[TreeRow], selected: Option<usize>) -> Self {
        let last = rows.len().checked_sub(1);
        let selected = last.zip(selected).and_then(|(last, row)| {
            let index = row.min(last);
            let row = rows.get(index)?;
            let parent = if row.depth == 0 {
                None
            } else {
                rows.get(..index)?.iter().rposition(|above| above.depth < row.depth)
            };
            let below = rows.get(index + 1);
            Some(SelectedRow {
                index,
                has_child_below: below.is_some_and(|below| below.depth > row.depth),
                has_children: row.has_children,
                expanded: row.expanded,
                parent,
            })
        });
        Self { last, selected }
    }

    pub(crate) fn input(self, key: Key, page: usize) -> Option<TreeInput> {
        let last = self.last?;
        let Some(row) = self.selected else {
            return matches!(
                key,
                Key::Down | Key::Up | Key::Home | Key::End | Key::PageDown | Key::PageUp
            )
            .then_some(TreeInput::Select(0));
        };
        let current = row.index;
        let page = page.max(1);
        Some(match key {
            Key::Down => TreeInput::Select((current + 1).min(last)),
            Key::Up => TreeInput::Select(current.saturating_sub(1)),
            Key::PageDown => TreeInput::Select(current.saturating_add(page).min(last)),
            Key::PageUp => TreeInput::Select(current.saturating_sub(page)),
            Key::Home => TreeInput::Select(0),
            Key::End => TreeInput::Select(last),
            Key::Right if row.has_children && !row.expanded => TreeInput::Toggle(current),
            Key::Right if row.expanded && row.has_child_below => TreeInput::Select(current + 1),
            Key::Left if row.expanded => TreeInput::Toggle(current),
            Key::Left => TreeInput::Select(row.parent?),
            Key::Space if row.has_children => TreeInput::Toggle(current),
            Key::Enter => TreeInput::Activate(current),
            _ => return None,
        })
    }
}

/// The visible rows of a hierarchy: every root, and the children of expanded nodes, depth first. Only expanded
/// branches are visited, so a huge collapsed tree costs as much as its roots.
pub fn flatten_tree<N>(
    roots: &[N],
    children: impl Fn(&N) -> &[N],
    id: impl Fn(&N) -> String,
    label: impl Fn(&N) -> String,
    expanded: &BTreeSet<String>,
) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    let mut stack: Vec<(&N, usize)> = roots.iter().rev().map(|node| (node, 0)).collect();
    while let Some((node, depth)) = stack.pop() {
        let node_id = id(node);
        let kids = children(node);
        let open = !kids.is_empty() && expanded.contains(&node_id);
        if open {
            stack.extend(kids.iter().rev().map(|child| (child, depth + 1)));
        }
        rows.push(TreeRow {
            id: node_id,
            label: label(node),
            depth,
            has_children: !kids.is_empty(),
            expanded: open,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Node(&'static str, Vec<Self>);

    fn sample() -> Vec<Node> {
        vec![
            Node("a", vec![Node("a1", vec![Node("a1x", vec![])]), Node("a2", vec![])]),
            Node("b", vec![]),
        ]
    }

    fn rows(expanded: &[&str]) -> Vec<TreeRow> {
        let expanded = expanded.iter().map(|id| (*id).to_owned()).collect();
        flatten_tree(
            &sample(),
            |n| &n.1,
            |n| n.0.to_owned(),
            |n| n.0.to_uppercase(),
            &expanded,
        )
    }

    fn ids(rows: &[TreeRow]) -> Vec<&str> {
        rows.iter().map(|row| row.id.as_str()).collect()
    }

    #[test]
    fn only_expanded_branches_are_shown_depth_first() {
        assert_eq!(ids(&rows(&[])), ["a", "b"]);
        assert_eq!(ids(&rows(&["a"])), ["a", "a1", "a2", "b"]);
        assert_eq!(ids(&rows(&["a", "a1"])), ["a", "a1", "a1x", "a2", "b"]);
        assert_eq!(
            ids(&rows(&["a1"])),
            ["a", "b"],
            "a child of a collapsed node stays hidden"
        );
        let shown = rows(&["a", "a1"]);
        assert_eq!(shown.iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 2, 1, 0]);
        assert!(shown[0].expanded && shown[0].has_children && !shown[4].has_children);
    }

    #[test]
    fn left_and_right_open_close_and_walk_the_hierarchy() {
        let shown = rows(&["a", "a1"]);
        assert_eq!(
            tree_key(Key::Left, &shown, Some(2), 5),
            Some(TreeInput::Select(1)),
            "to the parent"
        );
        assert_eq!(
            tree_key(Key::Left, &shown, Some(1), 5),
            Some(TreeInput::Toggle(1)),
            "collapse"
        );
        assert_eq!(
            tree_key(Key::Right, &shown, Some(1), 5),
            Some(TreeInput::Select(2)),
            "to the first child"
        );
        let closed = rows(&[]);
        assert_eq!(
            tree_key(Key::Right, &closed, Some(0), 5),
            Some(TreeInput::Toggle(0)),
            "expand"
        );
        assert_eq!(
            tree_key(Key::Right, &closed, Some(1), 5),
            None,
            "a leaf has nothing to open"
        );
        assert_eq!(tree_key(Key::Down, &closed, None, 5), Some(TreeInput::Select(0)));
        assert_eq!(tree_key(Key::Enter, &closed, Some(1), 5), Some(TreeInput::Activate(1)));
    }

    #[test]
    fn right_on_a_row_whose_children_are_not_there_yet_does_not_go_to_the_next_one() {
        let mut waiting = rows(&[]);
        waiting[0].expanded = true;
        assert_eq!(tree_key(Key::Right, &waiting, Some(0), 5), None);
        assert_eq!(tree_key(Key::Left, &waiting, Some(0), 5), Some(TreeInput::Toggle(0)));
    }

    #[test]
    fn collapsing_an_ancestor_moves_the_selection_onto_it() {
        let shown = rows(&["a", "a1"]);
        let mut state = TreeState {
            expanded: ["a", "a1"].map(String::from).into(),
            ..TreeState::default()
        };
        state.apply(TreeInput::Select(2), &shown);
        assert_eq!(state.selected.as_deref(), Some("a1x"));
        state.apply(TreeInput::Toggle(0), &shown);
        assert_eq!(state.selected.as_deref(), Some("a"));
        assert!(
            !state.expanded.contains("a") && state.expanded.contains("a1"),
            "the inner branch stays open"
        );
        state.apply(TreeInput::Toggle(4), &shown);
        assert!(!state.expanded.contains("b"), "a leaf does not expand");
        assert_eq!(
            state.apply(TreeInput::Activate(4), &shown),
            TreeOutcome::Activated("b".to_owned())
        );
    }
}
