use std::{collections::BTreeSet, ops::Range};

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{SelectStep, TypeAhead, starts_with};

use crate::row_drop::{RowCarry, RowDrop, RowGrab};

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

/// A menu asked for on a tree: `x` and `y` are in the window, for a [`crate::context_menu`] that is a child of the root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeMenu {
    /// `None` for the room below the rows.
    pub row: Option<usize>,
    pub x: f32,
    pub y: f32,
}

/// What the user did to a tree.
#[derive(Clone, Debug, PartialEq)]
pub enum TreeInput {
    Select(usize),
    /// The selection of a tree with [`crate::TreeView::selects_many`] changes.
    Choose(SelectStep),
    /// Expand or collapse the row: its disclosure mark was pressed, or Left, Right or Space asked for it.
    Toggle(usize),
    /// The mark of a parent that stays at the top ([`crate::TreeView::sticky_parents`]) was pressed: it closes and is
    /// selected, so that the tree scrolls to it and not to whatever comes to the place of its rows.
    CloseHeld(usize),
    /// Enter on the row, or a double click.
    Activate(usize),
    /// A menu of a tree with [`crate::TreeView::hears_menu`]. On a row that is not selected it selects that row first.
    Menu(TreeMenu),
    /// A letter typed at this time of the application's clock: the next row whose label starts with what was typed.
    Letter {
        letter: char,
        at_ms: u64,
    },
    /// Rows of a tree with [`crate::TreeView::carries_rows`] on their way, or something over a tree with
    /// [`crate::TreeView::takes_on_rows`].
    Carry(RowCarry),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TreeOutcome {
    Changed,
    Activated(String),
    /// Show the menu of what it is on.
    Menu(TreeMenu),
    /// What the node `from` stands for was let go on a row, or on the tree as a whole.
    Dropped(RowDrop),
}

/// Expanded nodes and the selection by id, plus the request counter that scrolls the selected row into view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeState {
    pub expanded: BTreeSet<String>,
    pub selected: Option<String>,
    /// Every selected row, for [`crate::TreeView::selects_many`]; `selected` is the one the keys go on from. A row that
    /// disappears under its collapsed ancestor is taken out: nothing out of sight is meant by "the selected ones".
    pub chosen: BTreeSet<String>,
    /// Where a range grown with Shift starts.
    pub anchor: Option<String>,
    pub reveal: u64,
    /// The letters typed so far of a label.
    pub typing: TypeAhead,
    /// The row pressed last, for [`Self::carried`].
    pub grab: RowGrab<String>,
}

impl TreeState {
    pub fn selected_row(&self, rows: &[TreeRow]) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        row_of(rows, selected)
    }

    pub(crate) fn choose(&mut self, step: SelectStep, rows: &[TreeRow]) {
        let id = |row: usize| rows.get(row).map(|row| row.id.clone());
        let anchor = || self.anchor.as_ref().and_then(|anchor| row_of(rows, anchor));
        match step {
            SelectStep::Only(row) => {
                let Some(id) = id(row) else { return };
                self.chosen.clear();
                self.chosen.insert(id.clone());
                self.start_at(id);
            }
            SelectStep::Toggle(row) => {
                let Some(id) = id(row) else { return };
                if !self.chosen.remove(&id) {
                    self.chosen.insert(id.clone());
                }
                self.start_at(id);
            }
            SelectStep::Extend(row) => match anchor() {
                Some(anchor) => {
                    self.chosen = between(rows, anchor, row).map(|row| row.id.clone()).collect();
                    self.go_to(id(row));
                }
                None => self.choose(SelectStep::Only(row), rows),
            },
            SelectStep::ExtendKeeping(row) => match anchor() {
                Some(anchor) => {
                    let adds = rows.get(anchor).is_some_and(|anchor| self.chosen.contains(&anchor.id));
                    for row in between(rows, anchor, row) {
                        if adds {
                            self.chosen.insert(row.id.clone());
                        } else {
                            self.chosen.remove(&row.id);
                        }
                    }
                    self.go_to(id(row));
                }
                None => self.choose(SelectStep::Toggle(row), rows),
            },
            SelectStep::Cursor(row) => self.go_to(id(row)),
            SelectStep::All { count } => {
                self.chosen = rows.iter().take(count).map(|row| row.id.clone()).collect();
            }
            SelectStep::Nothing => self.chosen.clear(),
        }
    }

    /// A row that is not selected is selected alone, and stays where it is under the menu that opens over it.
    pub(crate) fn select_for_menu(&mut self, index: usize, rows: &[TreeRow]) {
        let Some(row) = rows.get(index) else { return };
        if self.selected.as_ref() != Some(&row.id) && !self.chosen.contains(&row.id) {
            self.chosen = [row.id.clone()].into();
            self.anchor = Some(row.id.clone());
            self.selected = Some(row.id.clone());
        }
    }

    fn start_at(&mut self, id: String) {
        self.anchor = Some(id.clone());
        self.go_to(Some(id));
    }

    fn go_to(&mut self, id: Option<String>) {
        if id.is_some() {
            self.grab.take(id.clone());
            self.selected = id;
            self.reveal += 1;
        }
    }

    /// The rows under `rows[index]` are about to disappear: what was at one of them goes to that row.
    fn leave_children(&mut self, index: usize, rows: &[TreeRow]) {
        let Some(row) = rows.get(index) else { return };
        let inside = |id: &Option<String>| {
            (id.as_ref().and_then(|id| row_of(rows, id))).is_some_and(|inner| is_inside(rows, index, inner))
        };
        if inside(&self.anchor) {
            self.anchor = Some(row.id.clone());
        }
        if inside(&self.selected) {
            self.go_to(Some(row.id.clone()));
        }
        if self.chosen.is_empty() {
            return;
        }
        let children = rows.iter().skip(index + 1).take_while(|child| child.depth > row.depth);
        let taken = children.filter(|child| self.chosen.remove(&child.id)).count();
        if taken > 0 && self.chosen.is_empty() {
            self.chosen.insert(row.id.clone());
        }
    }

    /// `rows` are the ones the input refers to: the rows the tree showed when it was built.
    pub fn apply(&mut self, input: TreeInput, rows: &[TreeRow]) -> TreeOutcome {
        match input {
            TreeInput::Select(index) => {
                self.choose(SelectStep::Only(index), rows);
                TreeOutcome::Changed
            }
            TreeInput::Choose(step) => {
                self.choose(step, rows);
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
                if self.expanded.remove(&row.id) {
                    self.leave_children(index, rows);
                } else {
                    self.expanded.insert(row.id.clone());
                }
                self.grab.toggled();
                TreeOutcome::Changed
            }
            TreeInput::CloseHeld(index) => {
                self.choose(SelectStep::Only(index), rows);
                self.apply(TreeInput::Toggle(index), rows);
                TreeOutcome::Changed
            }
            TreeInput::Menu(menu) => {
                if let Some(row) = menu.row {
                    self.select_for_menu(row, rows);
                }
                TreeOutcome::Menu(menu)
            }
            TreeInput::Carry(step) => self.carry(step, rows),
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

pub(crate) fn row_of(rows: &[TreeRow], id: &str) -> Option<usize> {
    rows.iter().position(|row| row.id == id)
}

/// The rows from one to the other, both of them too, whichever is first.
fn between(rows: &[TreeRow], a: usize, b: usize) -> impl Iterator<Item = &TreeRow> {
    rows.iter().take(a.max(b).saturating_add(1)).skip(a.min(b))
}

/// How deep each of the rows `built` that can be opened is, and `None` for a leaf.
pub(crate) fn branches(rows: &[TreeRow], built: Range<usize>) -> Vec<Option<usize>> {
    let rows = rows.get(built).unwrap_or_default();
    rows.iter().map(|row| row.has_children.then_some(row.depth)).collect()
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
