use zelazo_app::{Key, Modifiers};

/// The narrowest a column can be dragged.
pub const MIN_COLUMN_WIDTH: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Ascending,
    Descending,
}

/// One column: the key names its nodes, the width is what the application keeps and a drag changes.
#[derive(Clone, Debug, PartialEq)]
pub struct TableColumn {
    pub key: String,
    pub title: String,
    pub width: f32,
}

impl TableColumn {
    pub fn new(key: impl Into<String>, title: impl Into<String>, width: f32) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width,
        }
    }
}

/// The column a cell of [`crate::Table::build_cells`] is in.
#[derive(Clone, Copy, Debug)]
pub struct CellAt<'a> {
    pub index: usize,
    pub key: &'a str,
}

/// What the user did to a table; one message type for pointer, keys and header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableInput {
    /// A row was pressed or reached with the keys.
    Select { row: usize, modifiers: Modifiers },
    /// Enter on the selected row, or a double click on a row.
    Activate(usize),
    /// A header was pressed.
    Sort(usize),
    /// A column separator was dragged; `width` is already at least [`MIN_COLUMN_WIDTH`].
    Resize { column: usize, width: f32 },
}

/// What the application has to do after [`TableState::apply`]: re-sort its rows or open one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOutcome {
    Changed,
    Sorted { column: usize, order: SortOrder },
    Activated(usize),
}

/// The state a table needs from its application, for applications that have nothing better: column widths, sort,
/// selection and the request counter that scrolls a newly selected row into view.
#[derive(Clone, Debug, PartialEq)]
pub struct TableState {
    pub columns: Vec<TableColumn>,
    pub sort: Option<(usize, SortOrder)>,
    pub selected: Option<usize>,
    pub reveal: u64,
}

impl TableState {
    pub fn new(columns: Vec<TableColumn>) -> Self {
        Self {
            columns,
            sort: None,
            selected: None,
            reveal: 0,
        }
    }

    /// A header pressed again reverses the order; another header sorts ascending by itself.
    pub fn apply(&mut self, input: TableInput) -> TableOutcome {
        match input {
            TableInput::Select { row, .. } => {
                self.selected = Some(row);
                self.reveal += 1;
                TableOutcome::Changed
            }
            TableInput::Activate(row) => {
                self.selected = Some(row);
                TableOutcome::Activated(row)
            }
            TableInput::Sort(column) => {
                let order = match self.sort {
                    Some((current, SortOrder::Ascending)) if current == column => SortOrder::Descending,
                    _ => SortOrder::Ascending,
                };
                self.sort = Some((column, order));
                TableOutcome::Sorted { column, order }
            }
            TableInput::Resize { column, width } => {
                if let Some(target) = self.columns.get_mut(column) {
                    target.width = width.max(MIN_COLUMN_WIDTH);
                }
                TableOutcome::Changed
            }
        }
    }
}

/// The row a key moves the selection to, or `None` for keys the table leaves alone.
pub fn table_key(key: Key, selected: Option<usize>, count: usize, page: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let current = selected.map(|row| row.min(last));
    let page = page.max(1);
    match key {
        Key::Down => Some(current.map_or(0, |row| (row + 1).min(last))),
        Key::Up => Some(current.map_or(0, |row| row.saturating_sub(1))),
        Key::PageDown => Some(current.map_or(0, |row| (row + page).min(last))),
        Key::PageUp => Some(current.map_or(0, |row| row.saturating_sub(page))),
        Key::Home => Some(0),
        Key::End => Some(last),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_the_selection_and_stop_at_the_ends() {
        assert_eq!(table_key(Key::Down, None, 10, 4), Some(0));
        assert_eq!(table_key(Key::Down, Some(9), 10, 4), Some(9));
        assert_eq!(table_key(Key::Up, Some(0), 10, 4), Some(0));
        assert_eq!(table_key(Key::PageDown, Some(3), 10, 4), Some(7));
        assert_eq!(table_key(Key::PageUp, Some(3), 10, 4), Some(0));
        assert_eq!(table_key(Key::End, None, 10, 4), Some(9));
        assert_eq!(table_key(Key::Home, Some(5), 10, 4), Some(0));
        assert_eq!(table_key(Key::Left, Some(5), 10, 4), None);
        assert_eq!(
            table_key(Key::Down, None, 0, 4),
            None,
            "an empty table has nothing to select"
        );
    }

    #[test]
    fn sorting_toggles_on_the_same_column_and_resizing_respects_the_minimum() {
        let mut state = TableState::new(vec![
            TableColumn::new("a", "A", 100.0),
            TableColumn::new("b", "B", 80.0),
        ]);
        let sorted = |column, order| TableOutcome::Sorted { column, order };
        assert_eq!(state.apply(TableInput::Sort(0)), sorted(0, SortOrder::Ascending));
        assert_eq!(state.apply(TableInput::Sort(0)), sorted(0, SortOrder::Descending));
        assert_eq!(state.apply(TableInput::Sort(0)), sorted(0, SortOrder::Ascending));
        assert_eq!(state.apply(TableInput::Sort(1)), sorted(1, SortOrder::Ascending));
        state.apply(TableInput::Resize { column: 1, width: 3.0 });
        assert_eq!(state.columns[1].width, MIN_COLUMN_WIDTH);
        state.apply(TableInput::Select {
            row: 4,
            modifiers: Modifiers::NONE,
        });
        assert_eq!((state.selected, state.reveal), (Some(4), 1));
    }
}
