use crate::{
    row_drop::RowDrop,
    table_input::{SortOrder, TableInput, TableMenu, TableOutcome, TableSpot},
    table_state::TableState,
    tree_state::{TreeInput, TreeOutcome, TreeRow, TreeState},
};

/// The state of a table whose rows are a tree ([`crate::Table::tree`]): the columns and the sort are in `table`, the open
/// rows and the selection, both by id, in `tree`. A sort or rows that come and go therefore keep the selection.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeTableState {
    pub table: TableState,
    pub tree: TreeState,
}

/// What the application has to do after [`TreeTableState::apply`], besides flattening its rows again.
#[derive(Clone, Debug, PartialEq)]
pub enum TreeTableOutcome {
    Changed,
    /// Sort the children of every node.
    Sorted {
        column: usize,
        order: SortOrder,
    },
    Activated(String),
    /// Show the menu of what it is on.
    Menu(TableMenu),
    /// As [`TableOutcome::Dropped`].
    Dropped(RowDrop),
}

impl TreeTableState {
    pub fn new(table: TableState) -> Self {
        Self {
            table,
            tree: TreeState::default(),
        }
    }

    /// `rows` are the ones the input refers to: the rows the table showed when it was built.
    pub fn apply(&mut self, input: TableInput, rows: &[TreeRow]) -> TreeTableOutcome {
        let in_tree = match input {
            TableInput::Select { row, .. } => TreeInput::Select(row),
            TableInput::Choose(step) => TreeInput::Choose(step),
            TableInput::Toggle(row) => TreeInput::Toggle(row),
            TableInput::CloseHeld(row) => TreeInput::CloseHeld(row),
            TableInput::Carry(step) => TreeInput::Carry(step),
            TableInput::Activate(row) => TreeInput::Activate(row),
            TableInput::Letter { letter, at_ms } => TreeInput::Letter { letter, at_ms },
            TableInput::Menu(menu) => {
                if let TableSpot::Row(row) = menu.on {
                    self.tree.select_for_menu(row, rows);
                }
                return TreeTableOutcome::Menu(menu);
            }
            of_table => {
                return match self.table.apply(of_table) {
                    TableOutcome::Sorted { column, order } => TreeTableOutcome::Sorted { column, order },
                    _ => TreeTableOutcome::Changed,
                };
            }
        };
        match self.tree.apply(in_tree, rows) {
            // A table asks for its menu itself.
            TreeOutcome::Changed | TreeOutcome::Menu(_) => TreeTableOutcome::Changed,
            TreeOutcome::Dropped(drop) => TreeTableOutcome::Dropped(drop),
            TreeOutcome::Activated(id) => TreeTableOutcome::Activated(id),
        }
    }
}
