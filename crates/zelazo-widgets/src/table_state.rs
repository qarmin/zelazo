use zelazo_app::Key;
use zelazo_behavior::{MultiSelection, SelectStep, TypeAhead, starts_with};

use crate::{
    cell_selection::{Cell, CellArea, CellSelection, CellSpan, CellStep, EditEnd},
    held_band::BandHold,
    row_drop::RowGrab,
    selection_band::Band,
    table_column::{MIN_COLUMN_WIDTH, TableColumn},
    table_input::{SortOrder, TableInput, TableMenu, TableOutcome, TableSpot},
};

/// The state a table needs from its application, for applications that have nothing better: column widths, sort,
/// selection and the request counter that scrolls a newly selected row into view.
#[derive(Clone, Debug, PartialEq)]
pub struct TableState {
    pub columns: Vec<TableColumn>,
    pub sort: Option<(usize, SortOrder)>,
    pub selected: Option<usize>,
    /// Every selected row, for [`crate::Table::selects_many`]; `selected` is its cursor.
    pub chosen: MultiSelection,
    pub reveal: u64,
    /// The selected cells, for [`crate::Table::selects_cells`]; `selected` is the row of their cursor.
    pub cells: CellSelection,
    /// The columns shown, by their places in `columns`, from the first to the last; see [`crate::Table::order`].
    pub order: Vec<usize>,
    typing: TypeAhead,
    /// The order before the header held now moved its column.
    order_before: Option<Vec<usize>>,
    band: BandHold,
    pub(crate) grab: RowGrab<usize>,
}

impl TableState {
    /// The columns are shown in the order given, one with the titles of the rows before the others wherever it stands:
    /// given last, it leaves the others the places they have in the application's data.
    pub fn new(columns: Vec<TableColumn>) -> Self {
        let titles = |column: &usize| columns.get(*column).is_some_and(|column| column.titles);
        let (mut order, others): (Vec<usize>, Vec<usize>) = (0..columns.len()).partition(titles);
        order.extend(others);
        Self {
            typing: TypeAhead::default(),
            order,
            order_before: None,
            band: BandHold::default(),
            grab: RowGrab::default(),
            columns,
            sort: None,
            selected: None,
            chosen: MultiSelection::default(),
            reveal: 0,
            cells: CellSelection::default(),
        }
    }

    pub fn shows(&self, column: usize) -> bool {
        self.order.contains(&column)
    }

    /// Hides a column or brings it back, before the shown ones that come after it in `columns`; titles of rows and columns
    /// that stand still come back among their like. The last one shown stays: a table without columns has no header to
    /// bring them back from.
    pub fn show(&mut self, column: usize, shown: bool) {
        if shown == self.shows(column) || column >= self.columns.len() {
            return;
        }
        if shown {
            let rank = |index: usize| {
                let column = self.columns.get(index);
                (column.map(|column| (!column.titles, !column.frozen)), index)
            };
            let place = self.order.iter().position(|&other| rank(other) > rank(column));
            self.order.insert(place.unwrap_or(self.order.len()), column);
        } else if self.order.len() > 1 {
            self.order.retain(|&other| other != column);
        }
    }

    fn move_column(&mut self, column: usize, to: usize) {
        if let Some(from) = self.order.iter().position(|&other| other == column) {
            let to = self.place_among_its_kind(column, to);
            if from == to {
                return;
            }
            self.order_before.get_or_insert_with(|| self.order.clone());
            self.order.remove(from);
            self.order.insert(to, column);
        }
    }

    /// Columns that stand still stay before those that scroll.
    fn place_among_its_kind(&self, column: usize, to: usize) -> usize {
        let still = |column: usize| self.columns.get(column).is_some_and(|column| column.frozen);
        let first = self.order.iter().take_while(|&&column| still(column)).count();
        let last = self.order.len() - 1;
        if still(column) {
            to.min(first.saturating_sub(1))
        } else {
            to.min(last).max(first)
        }
    }

    /// The columns shown up to `column` keep the width they have where a part is `per_part` wide.
    fn settle_widths(&mut self, column: usize, per_part: f64) {
        let Some(place) = self.order.iter().position(|&shown| shown == column) else {
            return;
        };
        for &index in self.order.iter().take(place + 1) {
            if let Some(settled) = self.columns.get_mut(index) {
                settled.width = settled.shown_width(per_part);
                settled.grow = 0.0;
            }
        }
    }

    fn sort(&mut self, column: usize) -> TableOutcome {
        let order = match self.sort {
            Some((current, SortOrder::Ascending)) if current == column => SortOrder::Descending,
            _ => SortOrder::Ascending,
        };
        self.sort = Some((column, order));
        TableOutcome::Sorted { column, order }
    }

    /// The rubber band held now, for [`crate::Table::rubber_band`].
    pub fn band(&self) -> Option<&Band> {
        self.band.band()
    }

    pub(crate) fn choose(&mut self, step: SelectStep) {
        self.chosen.apply(step);
        self.selected = self.chosen.cursor();
        self.grab.take(self.selected);
        if !matches!(step, SelectStep::All { .. } | SelectStep::Nothing) {
            self.reveal += 1;
        }
    }

    /// The rows stand elsewhere now, as after a sort: the selection follows them to where `place` says (`None` for a
    /// row that is gone) and its cursor is scrolled into view. Of selected cells, which would not stand together any more,
    /// the one of the cursor stays, and it goes on being edited.
    pub fn rows_moved(&mut self, place: impl Fn(usize) -> Option<usize>) {
        self.cells.moved(&place);
        self.grab.moved(&place);
        self.chosen.moved(place);
        self.band.forget();
        let of_cells = self.cells.cursor().map(|cell| cell.row);
        self.selected = of_cells.or_else(|| self.chosen.cursor());
        self.reveal += 1;
    }

    /// Nothing is selected and the keys start anew, as when the table shows other rows.
    pub fn deselect(&mut self) {
        self.chosen = MultiSelection::default();
        self.band.forget();
        self.grab.take(None);
        self.cells.clear();
        self.selected = None;
    }

    /// The selected cells of a table of `count` rows with [`crate::Table::selects_cells`].
    pub fn area(&self, count: usize) -> CellArea {
        let titles = |column: &usize| self.columns.get(*column).is_some_and(|column| column.titles);
        let columns: Vec<usize> = self.order.iter().copied().filter(|column| !titles(column)).collect();
        self.cells.area(count, &columns)
    }

    /// The cursor of the cells went somewhere.
    fn follow_cells(&mut self) {
        self.selected = self.cells.cursor().map(|cell| cell.row);
        self.reveal += 1;
    }

    fn end_edit(&mut self, end: EditEnd) -> TableOutcome {
        let Some(cell) = self.cells.end_edit(end) else {
            return TableOutcome::Changed;
        };
        if end.by_key {
            self.follow_cells();
        }
        TableOutcome::Edited { cell, keep: end.keep }
    }

    fn step_cells(&mut self, step: CellStep) -> TableOutcome {
        let edited = self.cells.edited();
        self.cells.step(step);
        self.follow_cells();
        match edited {
            // A press on another cell may be heard before the field learns that it lost the focus.
            Some(cell) => TableOutcome::Edited { cell, keep: true },
            None => TableOutcome::Changed,
        }
    }

    /// A header pressed again reverses the order; another header sorts ascending by itself.
    pub fn apply(&mut self, input: TableInput) -> TableOutcome {
        match input {
            TableInput::Select { row, .. } => {
                self.choose(SelectStep::Only(row));
                TableOutcome::Changed
            }
            TableInput::Choose(step) => {
                self.choose(step);
                TableOutcome::Changed
            }
            TableInput::Activate(row) => {
                self.selected = Some(row);
                TableOutcome::Activated(row)
            }
            TableInput::Band(rows) => {
                if rows.begins() {
                    self.band.begin(rows.step, &self.chosen);
                }
                self.band
                    .follow(rows.step, &mut self.chosen, |band| vec![rows.under(band)]);
                TableOutcome::Changed
            }
            TableInput::Menu(menu) => {
                if let TableSpot::Row(row) = menu.on
                    && self.selected != Some(row)
                    && !self.chosen.contains(row)
                {
                    self.chosen.apply(SelectStep::Only(row));
                    self.selected = Some(row);
                }
                TableOutcome::Menu(self.menu_of_cells(menu))
            }
            TableInput::Toggle(_) | TableInput::CloseHeld(_) => {
                self.grab.toggled();
                TableOutcome::Changed
            }
            TableInput::DropBand => {
                self.band.give_up(&mut self.chosen);
                self.selected = self.chosen.cursor();
                TableOutcome::Changed
            }
            TableInput::Letter { letter, at_ms } => TableOutcome::Typed { letter, at_ms },
            TableInput::Cell(step) => self.step_cells(step),
            TableInput::DragCells { to, begins } => {
                // Not scrolled to: the drag scrolls at the edges by itself.
                if self.cells.drag(to, begins) {
                    self.selected = Some(to.row);
                }
                TableOutcome::Changed
            }
            TableInput::AllCells { first, last } => {
                self.cells.select_all(first, last);
                self.selected = Some(first.row);
                TableOutcome::Changed
            }
            TableInput::EditCell { cell, typed } => {
                self.cells.edit(cell, typed.is_some());
                self.follow_cells();
                TableOutcome::Edits { cell, typed }
            }
            TableInput::EndEdit(end) => self.end_edit(end),
            TableInput::Carry(step) => self.carry(step),
            TableInput::Ask(ask) => TableOutcome::Asked(ask),
            TableInput::Sort(column) => self.sort(column),
            TableInput::MoveColumn { column, to } => {
                self.move_column(column, to);
                TableOutcome::Changed
            }
            TableInput::PutColumn { column, to } => {
                self.move_column(column, to);
                self.order_before = None;
                TableOutcome::Changed
            }
            TableInput::DropColumn { column, on_header } => {
                if self.order_before.take().is_none() && on_header {
                    self.sort(column)
                } else {
                    TableOutcome::Changed
                }
            }
            TableInput::PutColumnBack => {
                if let Some(before) = self.order_before.take() {
                    self.order = before;
                }
                TableOutcome::Changed
            }
            TableInput::Resize {
                column,
                width,
                per_part,
            } => {
                self.settle_widths(column, per_part);
                if let Some(target) = self.columns.get_mut(column) {
                    target.width = width.max(MIN_COLUMN_WIDTH);
                }
                TableOutcome::Changed
            }
        }
    }
}

impl TableState {
    /// After [`TableOutcome::Typed`]: selects the next of `count` rows whose name starts with the letters typed so far.
    pub fn go_to_name<'n>(&mut self, letter: char, at_ms: u64, count: usize, name: impl Fn(usize) -> &'n str) {
        let starts = |row: usize, typed: &str| starts_with(name(row), typed);
        if let Some(row) = self.typing.letter(letter, at_ms, count, self.selected, starts) {
            self.choose(SelectStep::Only(row));
        }
    }
}

impl TableState {
    /// A menu asked for on what is not selected selects it, in a table whose cells are selected: the cell, or the row
    /// whose title it is.
    fn menu_of_cells(&mut self, mut menu: TableMenu) -> TableMenu {
        if !menu.of_cells {
            return menu;
        }
        let is_title = |column: &usize| self.columns.get(*column).is_some_and(|column| column.titles);
        let on_title = menu.column.is_some_and(|column| is_title(&column));
        if let TableSpot::Header(column) = &mut menu.on {
            *column = column.filter(|column| !is_title(column));
        }
        if on_title {
            menu.column = None;
        }
        let of_row = || {
            self.order
                .iter()
                .copied()
                .find(|column| !is_title(column))
                .filter(|_| on_title)
        };
        if let (TableSpot::Row(row), Some(column)) = (menu.on, menu.column.or_else(of_row))
            && !self.area(row + 1).contains(Cell { row, column })
        {
            self.cells.step(CellStep {
                span: on_title.then_some(CellSpan::Rows),
                ..CellStep::only(Cell { row, column })
            });
        }
        menu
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
        Key::PageDown => Some(current.map_or(0, |row| row.saturating_add(page).min(last))),
        Key::PageUp => Some(current.map_or(0, |row| row.saturating_sub(page))),
        Key::Home => Some(0),
        Key::End => Some(last),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::Modifiers;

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
    fn a_moved_column_changes_only_the_order_and_a_drop_without_a_move_sorts() {
        let column = |key: &str| TableColumn::new(key, key, 50.0);
        let mut state = TableState::new(vec![column("a"), column("b"), column("c")]);
        state.apply(TableInput::MoveColumn { column: 0, to: 2 });
        assert_eq!(state.order, [1, 2, 0]);
        let drop = |on_header| TableInput::DropColumn { column: 0, on_header };
        assert_eq!(state.apply(drop(true)), TableOutcome::Changed);
        assert_eq!(state.apply(drop(false)), TableOutcome::Changed);
        assert_eq!(state.sort, None);
        assert!(matches!(
            state.apply(drop(true)),
            TableOutcome::Sorted { column: 0, .. }
        ));
        state.apply(TableInput::MoveColumn { column: 7, to: 0 });
        assert_eq!(state.order, [1, 2, 0]);
    }

    #[test]
    fn a_column_that_stands_still_comes_back_among_those() {
        let column = |key: &str| TableColumn::new(key, key, 50.0);
        let columns = vec![
            column("a"),
            column("b").frozen(),
            column("c").frozen(),
            column("n").titles_rows(),
        ];
        let mut state = TableState::new(columns);
        state.order = vec![3, 1, 2, 0];
        for column in [3, 2, 1] {
            state.show(column, false);
            state.show(column, true);
            assert_eq!(state.order, [3, 1, 2, 0], "column {column}");
        }
    }

    #[test]
    fn the_cell_being_edited_goes_along_with_its_row() {
        let mut state = TableState::new(vec![TableColumn::new("a", "A", 50.0)]);
        let cell = |row| Cell { row, column: 0 };
        state.apply(TableInput::EditCell {
            cell: cell(2),
            typed: None,
        });
        state.rows_moved(|row| Some(9 - row));
        assert_eq!((state.cells.edited(), state.selected), (Some(cell(7)), Some(7)));
        assert_eq!(state.area(10).rows, 7..8);
        state.rows_moved(|_| None);
        assert_eq!((state.cells.cursor(), state.selected), (None, None));
    }

    #[test]
    fn letters_select_the_next_row_of_that_name_and_a_pause_starts_a_new_one() {
        let names = ["Beta", "alpha", "beach", "Żuk"];
        let mut state = TableState::new(vec![TableColumn::new("a", "A", 50.0)]);
        let mut letter = |letter, at_ms| {
            assert_eq!(
                state.apply(TableInput::Letter { letter, at_ms }),
                TableOutcome::Typed { letter, at_ms }
            );
            state.go_to_name(letter, at_ms, names.len(), |row| names[row]);
            state.selected
        };
        assert_eq!(letter('b', 0), Some(0));
        assert_eq!(letter('e', 100), Some(0), "still the same row");
        assert_eq!(letter('a', 200), Some(2));
        assert_eq!(letter('a', 5000), Some(1));
        assert_eq!(letter('ż', 9000), Some(3));
        assert_eq!(letter('x', 12_000), Some(3), "nothing of that name");
        state.go_to_name('b', 20_000, 0, |_| "");
        assert_eq!(state.selected, Some(3));
    }

    #[test]
    fn columns_are_hidden_and_come_back_and_one_always_stays() {
        let column = |key: &str| TableColumn::new(key, key, 50.0);
        let mut state = TableState::new(vec![column("a"), column("b"), column("c")]);
        state.show(1, false);
        assert_eq!(state.order, [0, 2]);
        state.show(1, true);
        state.show(1, true);
        state.show(9, true);
        assert_eq!(state.order, [0, 1, 2]);
        for index in 0..3 {
            state.show(index, false);
        }
        assert_eq!(state.order, [2]);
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
        state.apply(TableInput::Resize {
            column: 1,
            width: 3.0,
            per_part: 0.0,
        });
        assert_eq!(state.columns[1].width, MIN_COLUMN_WIDTH);
        state.apply(TableInput::Select {
            row: 4,
            modifiers: Modifiers::NONE,
        });
        assert_eq!((state.selected, state.reveal), (Some(4), 1));
    }
}
