//! What the user does to a table, and what the application has to do about it.

use std::ops::Range;

use zelazo_app::Modifiers;
use zelazo_behavior::SelectStep;
use zelazo_ir::BORDER_WIDTH;

use crate::{
    cell_selection::{Cell, CellAsk, CellStep, EditEnd},
    held_band::BandStep,
    list_many::crossed,
    row_drop::{RowCarry, RowDrop},
    selection_band::Band,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Ascending,
    Descending,
}

/// The column a cell of [`crate::Table::build_cells`] is in.
#[derive(Clone, Copy, Debug)]
pub struct CellAt<'a> {
    pub index: usize,
    pub key: &'a str,
}

/// What of a table is at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableSpot {
    Row(usize),
    /// The header of the column, by its place in the columns given, or of none beside the last one and none on the [titles of the rows](crate::TableColumn::titles_rows).
    Header(Option<usize>),
    /// Below the last row.
    Blank,
}

/// A menu asked for on a table: `x` and `y` are in the window, for a [`crate::context_menu`] that is a child of the root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableMenu {
    pub on: TableSpot,
    /// The column under the pointer, by its place in the columns given; none beside the last one.
    pub column: Option<usize>,
    pub x: f32,
    pub y: f32,
    /// Of a table whose cells are selected.
    pub(crate) of_cells: bool,
}

impl TableMenu {
    /// The menu of a cell in a table whose cells are selected, as a press at this point of the window asks for it.
    pub const fn of_cell(cell: Cell, x: f32, y: f32) -> Self {
        Self {
            on: TableSpot::Row(cell.row),
            column: Some(cell.column),
            x,
            y,
            of_cells: true,
        }
    }
}

/// What the user did to a table; one message type for pointer, keys and header.
#[derive(Clone, Debug, PartialEq)]
pub enum TableInput {
    /// A row was pressed or reached with the keys.
    Select { row: usize, modifiers: Modifiers },
    /// The selection of a table with [`crate::Table::selects_many`] changes.
    Choose(SelectStep),
    /// Enter on the selected row, or a double click on a row.
    Activate(usize),
    /// A row of a table that is a [tree](crate::Table::tree) opens or closes; [`crate::TreeTableState`] does it, a
    /// [`crate::TableState`] alone does not know of levels.
    Toggle(usize),
    /// The mark of a parent that stays at the top ([`crate::Table::sticky_parents`]) was pressed: it closes and is selected.
    CloseHeld(usize),
    /// A header was pressed, or Enter or Space on the one that has the focus.
    Sort(usize),
    /// A column separator was dragged, or an arrow with Shift pressed on the header; `width` is already at least [`crate::MIN_COLUMN_WIDTH`]. `per_part` is what each part
    /// of a column that [grows](crate::TableColumn::grows) got in the last frame: [`crate::TableState`] gives the columns before
    /// this one the width they were shown with, and they grow no more.
    Resize { column: usize, width: f32, per_part: f64 },
    /// The header of a table with [`crate::Table::reorderable`] is dragged and its column belongs at the place `to`
    /// among those shown, often the one it has.
    MoveColumn { column: usize, to: usize },
    /// That header was let go after the pointer moved, maybe only by a jitter of the hand: `on_header`, the pointer still
    /// being on it, and with the column where it was this is a press and sorts, else it does not.
    DropColumn { column: usize, on_header: bool },
    /// An arrow with Alt on the header of a table with [`crate::Table::reorderable`]: its column goes to the place `to` among
    /// those shown and stays there.
    PutColumn { column: usize, to: usize },
    /// The drag of a header was given up (Escape, a finger taken away): the columns stand as before it.
    PutColumnBack,
    /// A step of a rubber band over a table with [`crate::Table::rubber_band`].
    Band(RowBand),
    /// The band was given up: Escape, or a finger taken away.
    DropBand,
    /// A menu of a table with [`crate::Table::hears_menu`]. On a row that is not selected it selects that row first.
    Menu(TableMenu),
    /// A letter typed at this time of the application's clock, of a table with [`crate::Table::hears_letters`].
    Letter { letter: char, at_ms: u64 },
    /// A cell of a table with [`crate::Table::selects_cells`] was pressed or reached with the keys.
    Cell(CellStep),
    /// The pointer is dragged over that cell; `begins` is told by the first step: whether it began on a cell.
    DragCells { to: Cell, begins: Option<bool> },
    /// Ctrl+A or a press on the corner over the titles of the rows: every cell, of which these are the first and the last.
    AllCells { first: Cell, last: Cell },
    /// The value of a cell is to be edited, instead of it a letter that was typed (see [`crate::Table::edits_cells`]).
    EditCell { cell: Cell, typed: Option<char> },
    /// The field in the edited cell lost the focus or heard Enter, Tab or Escape.
    EndEdit(EditEnd),
    /// A key asked something for the selected cells.
    Ask(CellAsk),
    /// Rows of a table with [`crate::Table::carries_rows`] on their way, or something over a table with
    /// [`crate::Table::takes_on_rows`].
    Carry(RowCarry),
}

/// Where a rubber band was dragged to over the rows of a table, as if the table had no header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowBand {
    pub(crate) step: BandStep,
    pub(crate) count: usize,
    pub(crate) row_height: f32,
}

impl RowBand {
    /// It began on a row or below them, and not on a header that keeps its drag to itself.
    pub(crate) fn begins(self) -> bool {
        let drag = self.step.drag;
        drag.started && drag.y - drag.dy >= BORDER_WIDTH
    }

    pub(crate) fn under(self, band: &Band) -> Range<usize> {
        let (_, top, _, height) = band.rect();
        let top = top - f64::from(BORDER_WIDTH);
        crossed(top, top + height, f64::from(self.row_height), self.count)
    }
}

/// What the application has to do after [`crate::TableState::apply`]: re-sort its rows or open one.
#[derive(Clone, Debug, PartialEq)]
pub enum TableOutcome {
    Changed,
    Sorted {
        column: usize,
        order: SortOrder,
    },
    Activated(usize),
    /// Show the menu of what it is on.
    Menu(TableMenu),
    /// Put the value of this cell, or the letter typed on it, into the text that the field built in it shows.
    Edits {
        cell: Cell,
        typed: Option<char>,
    },
    /// The edit of this cell is over; `keep` is false when it was given up.
    Edited {
        cell: Cell,
        keep: bool,
    },
    /// Do this with the selected cells ([`crate::TableState::area`]).
    Asked(CellAsk),
    /// A letter of a row's name: the names are the application's, so it hands both to [`crate::TableState::go_to_name`].
    Typed {
        letter: char,
        at_ms: u64,
    },
    /// What the node `from` stands for was let go on a row, or on the table as a whole.
    Dropped(RowDrop),
}
