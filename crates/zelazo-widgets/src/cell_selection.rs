//! Which cells of a table are selected, where the keys go on from, and the cell that is being edited.

use std::ops::Range;

use zelazo_app::{Key, Modifiers};

/// A cell of a table: its row, and its column by its place in the columns given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
}

/// What a selection of cells covers between its two corners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellSpan {
    #[default]
    Cells,
    /// The whole rows between them.
    Rows,
    /// The whole columns between them.
    Columns,
}

/// One step of a selection of cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellStep {
    /// The cursor goes there.
    pub to: Cell,
    /// The other corner of the selection stays where it was (Shift); without it the selection is that cell alone.
    pub extends: bool,
    /// What the selection covers from now on; `None` leaves it as it was.
    pub span: Option<CellSpan>,
}

impl CellStep {
    /// That cell and no other.
    pub const fn only(cell: Cell) -> Self {
        Self {
            to: cell,
            extends: false,
            span: Some(CellSpan::Cells),
        }
    }
}

/// What was asked for the selected cells by a key; the cells are the application's, so it does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellAsk {
    /// Ctrl+C: `Task::copy_to_clipboard` with [`crate::cells_to_text`].
    Copy,
    /// Ctrl+X: a copy, then the cells are emptied.
    Cut,
    /// Ctrl+V: `Task::read_clipboard`, then [`crate::cells_from_text`] from the first selected cell on.
    Paste,
    /// Delete or Backspace.
    Clear,
}

/// The end of an edit of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditEnd {
    /// The new value is taken; Escape gives it up.
    pub keep: bool,
    /// The cell the cursor goes to then (Enter, Tab).
    pub then: Option<Cell>,
    /// A key ended it, so the keys go back to the table; the pointer took the focus where it wanted.
    pub by_key: bool,
}

/// The selected cells, as rows and as columns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellArea {
    pub rows: Range<usize>,
    /// By their places in the columns given, in the order they are shown.
    pub columns: Vec<usize>,
}

impl CellArea {
    pub fn contains(&self, cell: Cell) -> bool {
        self.rows.contains(&cell.row) && self.columns.contains(&cell.column)
    }

    /// How many cells it has.
    pub fn len(&self) -> usize {
        self.rows.len().saturating_mul(self.columns.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The selection of a table with [`crate::Table::selects_cells`]: a block of cells between the one it began with and
/// the cursor, whole rows or whole columns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellSelection {
    cursor: Option<Cell>,
    anchor: Option<Cell>,
    span: CellSpan,
    editing: bool,
    /// A letter began the edit, in place of the value.
    typed: bool,
    /// The drag held now began on a cell.
    dragged: bool,
    /// A key ended an edit and nothing was done since: the field that had the focus is gone.
    pub(crate) returns: bool,
    /// Counts the edits ended by a key.
    pub(crate) ended: u64,
}

impl CellSelection {
    /// The cell the keys go on from, a corner of the selection.
    pub fn cursor(&self) -> Option<Cell> {
        self.cursor
    }

    /// The cell whose value is being edited.
    pub fn edited(&self) -> Option<Cell> {
        self.cursor.filter(|_| self.editing)
    }

    /// Whether that cell is the one being edited, so that the application builds a field in it.
    pub fn edits(&self, row: usize, column: usize) -> bool {
        self.edited() == Some(Cell { row, column })
    }

    pub fn span(&self) -> CellSpan {
        self.span
    }

    /// The selected cells of a table of `count` rows that shows these columns in this order.
    pub fn area(&self, count: usize, columns: &[usize]) -> CellArea {
        let (Some(cursor), Some(anchor)) = (self.cursor, self.anchor) else {
            return CellArea::default();
        };
        let between = |a: usize, b: usize| a.min(b)..a.max(b) + 1;
        let rows = match self.span {
            CellSpan::Columns => 0..count,
            CellSpan::Cells | CellSpan::Rows => {
                let rows = between(cursor.row, anchor.row);
                rows.start.min(count)..rows.end.min(count)
            }
        };
        let columns = if self.span == CellSpan::Rows {
            columns.to_vec()
        } else {
            let place = |column: usize| columns.iter().position(|&shown| shown == column);
            // A corner whose column was hidden since: what is left of the block is the other one.
            let corners = match (place(cursor.column), place(anchor.column)) {
                (Some(cursor), Some(anchor)) => Some(between(cursor, anchor)),
                (Some(place), None) | (None, Some(place)) => Some(place..place + 1),
                (None, None) => None,
            };
            corners
                .and_then(|places| columns.get(places))
                .map_or_default(<[usize]>::to_vec)
        };
        CellArea { rows, columns }
    }

    pub fn step(&mut self, step: CellStep) {
        self.returns = false;
        self.editing = false;
        if !step.extends || self.anchor.is_none() {
            self.anchor = Some(step.to);
        }
        self.cursor = Some(step.to);
        if let Some(span) = step.span {
            self.span = span;
        }
    }

    /// A step of a drag with the pointer over a cell; `begins` is whether its first step began on a cell.
    pub(crate) fn drag(&mut self, to: Cell, begins: Option<bool>) -> bool {
        if let Some(begins) = begins {
            self.dragged = begins;
        }
        let moves = self.dragged && self.cursor != Some(to);
        if moves {
            self.step(CellStep {
                to,
                extends: true,
                span: None,
            });
        }
        moves
    }

    /// The value of this cell is edited from now on, or replaced by a letter that was `typed`.
    pub fn edit(&mut self, cell: Cell, typed: bool) {
        self.step(CellStep::only(cell));
        self.editing = true;
        self.typed = typed;
    }

    /// Whether an edit begins with the whole value selected, so that typing replaces it.
    pub(crate) fn selects_value(&self) -> bool {
        !self.typed
    }

    /// The whole table, from its first cell to its last.
    pub fn select_all(&mut self, first: Cell, last: Cell) {
        self.step(CellStep::only(last));
        self.step(CellStep {
            to: first,
            extends: true,
            span: Some(CellSpan::Rows),
        });
    }

    /// The edit is over; the cell it was in, when there was one.
    pub fn end_edit(&mut self, end: EditEnd) -> Option<Cell> {
        let edited = self.edited()?;
        self.step(CellStep::only(end.then.unwrap_or(edited)));
        if end.by_key {
            self.returns = true;
            self.ended += 1;
        }
        Some(edited)
    }

    /// The cursor goes along with its row to where `place` says, alone of the block it was a corner of.
    pub(crate) fn moved(&mut self, place: impl Fn(usize) -> Option<usize>) {
        let Some(cursor) = self.cursor else {
            return;
        };
        let Some(row) = place(cursor.row) else {
            self.clear();
            return;
        };
        let whole_columns = self.anchor.filter(|_| self.span == CellSpan::Columns);
        let column = whole_columns.map_or(cursor.column, |anchor| anchor.column);
        self.cursor = Some(Cell { row, ..cursor });
        self.anchor = Some(Cell { row, column });
    }

    /// Nothing is selected and nothing edited, as when the table shows other rows.
    pub fn clear(&mut self) {
        *self = Self {
            ended: self.ended,
            ..Self::default()
        };
    }
}

/// What the keys of a table of cells need to know of it.
#[derive(Clone, Debug)]
pub(crate) struct CellKeys {
    pub cursor: Option<Cell>,
    pub count: usize,
    pub page: usize,
    /// The columns that can be selected, in the order they are shown.
    pub columns: Vec<usize>,
    /// The arrow keys that go the way the text runs and back.
    pub onward: Key,
    pub back: Key,
}

impl CellKeys {
    /// Where the cursor stands: its row, and the place of its column among those shown.
    fn place(&self) -> Option<(usize, usize)> {
        let cursor = self.cursor?;
        let place = self.columns.iter().position(|&column| column == cursor.column);
        Some((cursor.row.min(self.count.checked_sub(1)?), place.unwrap_or(0)))
    }

    fn cell(&self, row: usize, place: usize) -> Option<Cell> {
        let column = *self.columns.get(place)?;
        (row < self.count).then_some(Cell { row, column })
    }

    /// The cell so many rows and columns on, kept inside the table.
    pub fn beside(&self, down: isize, along: isize) -> Option<Cell> {
        let (row, place) = self.place()?;
        let last = (self.count - 1, self.columns.len().checked_sub(1)?);
        self.cell(
            row.saturating_add_signed(down).min(last.0),
            place.saturating_add_signed(along).min(last.1),
        )
    }

    /// The step a key takes, or `None` for a key that moves nothing.
    pub fn step(&self, key: Key, modifiers: Modifiers) -> Option<CellStep> {
        let (last_row, last) = (self.count.checked_sub(1)?, self.columns.len().checked_sub(1)?);
        if modifiers.is_command() {
            return None;
        }
        let ctrl = modifiers.ctrl;
        let Some((row, place)) = self.place() else {
            let starts = [Key::Up, Key::Down, Key::Left, Key::Right, Key::Home, Key::End];
            return starts
                .contains(&key)
                .then(|| self.cell(0, 0).map(CellStep::only))
                .flatten();
        };
        let page = self.page.max(1);
        let whole = |span| {
            Some(CellStep {
                to: self.cell(row, place)?,
                extends: true,
                span: Some(span),
            })
        };
        let (row, place) = match key {
            Key::Space if ctrl => return whole(CellSpan::Columns),
            Key::Space if modifiers.shift => return whole(CellSpan::Rows),
            _ if key == self.onward => (row, if ctrl { last } else { (place + 1).min(last) }),
            _ if key == self.back => (row, if ctrl { 0 } else { place.saturating_sub(1) }),
            Key::Down => (if ctrl { last_row } else { (row + 1).min(last_row) }, place),
            Key::Up => (if ctrl { 0 } else { row.saturating_sub(1) }, place),
            Key::PageDown => (row.saturating_add(page).min(last_row), place),
            Key::PageUp => (row.saturating_sub(page), place),
            Key::Home => (if ctrl { 0 } else { row }, 0),
            Key::End => (if ctrl { last_row } else { row }, last),
            _ => return None,
        };
        Some(CellStep {
            to: self.cell(row, place)?,
            extends: modifiers.shift,
            span: (!modifiers.shift).then_some(CellSpan::Cells),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn cell(row: usize, column: usize) -> Cell {
        Cell { row, column }
    }

    fn keys(cursor: Option<Cell>) -> CellKeys {
        CellKeys {
            cursor,
            count: 100,
            page: 10,
            columns: vec![0, 3, 1],
            onward: Key::Right,
            back: Key::Left,
        }
    }

    #[test]
    fn the_keys_walk_the_columns_in_the_order_they_are_shown() {
        let step = |from, key, modifiers| keys(Some(from)).step(key, modifiers).map(|step| step.to);
        let none = Modifiers::NONE;
        assert_eq!(step(cell(0, 0), Key::Right, none), Some(cell(0, 3)));
        assert_eq!(step(cell(0, 1), Key::Right, none), Some(cell(0, 1)), "the last one");
        assert_eq!(step(cell(5, 3), Key::End, none), Some(cell(5, 1)));
        assert_eq!(step(cell(5, 3), Key::Home, Modifiers::CTRL), Some(cell(0, 0)));
        assert_eq!(step(cell(5, 3), Key::Down, Modifiers::CTRL), Some(cell(99, 3)));
        assert_eq!(step(cell(95, 3), Key::PageDown, none), Some(cell(99, 3)));
        assert_eq!(step(cell(5, 3), Key::Tab, none), None);
        assert_eq!(keys(None).step(Key::Down, none), Some(CellStep::only(cell(0, 0))));
    }

    #[test]
    fn shift_grows_a_block_and_a_step_without_it_ends_it() {
        let mut selection = CellSelection::default();
        selection.step(CellStep::only(cell(4, 3)));
        for key in [Key::Right, Key::Up, Key::Up] {
            let step = keys(selection.cursor()).step(key, Modifiers::SHIFT).unwrap();
            selection.step(step);
        }
        let area = selection.area(100, &[0, 3, 1]);
        assert_eq!((area.rows.clone(), area.columns.as_slice()), (2..5, &[3, 1][..]));
        assert_eq!((area.len(), area.contains(cell(4, 1))), (6, true));
        let rows = keys(selection.cursor()).step(Key::Space, Modifiers::SHIFT).unwrap();
        selection.step(rows);
        assert_eq!(selection.area(100, &[0, 3, 1]).columns, [0, 3, 1]);
        selection.step(keys(selection.cursor()).step(Key::Down, Modifiers::NONE).unwrap());
        assert_eq!(selection.area(100, &[0, 3, 1]).len(), 1);
    }

    #[test]
    fn a_block_with_a_hidden_corner_and_a_shorter_table_stay_inside_it() {
        let mut selection = CellSelection::default();
        selection.step(CellStep::only(cell(4, 3)));
        selection.step(CellStep {
            to: cell(9, 1),
            extends: true,
            span: None,
        });
        assert_eq!(selection.area(6, &[0, 1]).columns, [1]);
        assert_eq!(selection.area(6, &[0, 1]).rows, 4..6);
        assert!(selection.area(2, &[0, 1]).is_empty());
        assert!(selection.area(6, &[2]).is_empty());
    }

    #[test]
    fn an_edit_ends_once() {
        let mut selection = CellSelection::default();
        selection.edit(cell(1, 1), false);
        assert!(selection.edits(1, 1));
        let end = EditEnd {
            keep: true,
            then: Some(cell(2, 1)),
            by_key: true,
        };
        assert_eq!(selection.end_edit(end), Some(cell(1, 1)));
        assert_eq!(selection.cursor(), Some(cell(2, 1)));
        assert_eq!(
            selection.end_edit(end),
            None,
            "the field that loses the focus asks again"
        );
    }
}
