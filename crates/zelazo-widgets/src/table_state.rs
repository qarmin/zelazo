use std::ops::Range;

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{MultiSelection, SelectStep, TypeAhead, starts_with};
use zelazo_ir::{BORDER_WIDTH, Justify};

use crate::{
    held_band::{BandHold, BandStep},
    list_many::crossed,
    selection_band::Band,
};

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
    /// How wide it is, or the least it is when it [grows](Self::grows).
    pub width: f32,
    /// Its part of the width the columns leave empty, against those of the others; 0 keeps it at `width`.
    pub grow: f32,
    /// Where its title and its cells stand.
    pub align: Justify,
}

impl TableColumn {
    pub fn new(key: impl Into<String>, title: impl Into<String>, width: f32) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width,
            grow: 0.0,
            align: Justify::Start,
        }
    }

    /// Its title and its cells stand at the far edge, so that the digits of numbers below each other line up.
    #[must_use]
    pub fn at_end(mut self) -> Self {
        self.align = Justify::End;
        self
    }

    /// Takes `parts` of the width that the columns of the table leave empty, beside what the others that grow take: the
    /// name of a file is wide in a wide window. It ends for this column and for those before it when the user drags
    /// its edge, so that the edge stays under the pointer; those after it go on sharing what is left.
    #[must_use]
    pub fn grows(mut self, parts: f32) -> Self {
        self.grow = parts;
        self
    }

    /// In `f64`, where neither the sum of the parts nor what one of them gets runs out of numbers.
    pub(crate) fn parts(&self) -> f64 {
        if self.grow.is_finite() {
            f64::from(self.grow.max(0.0))
        } else {
            0.0
        }
    }

    /// Its width where each part of what is left is `per_part` wide, whole so that its edge is sharp.
    pub(crate) fn shown_width(&self, per_part: f64) -> f32 {
        let more = (self.parts() * per_part) as f32;
        if more > 0.0 {
            (self.width + more).floor().max(self.width)
        } else {
            self.width
        }
    }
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
    /// The header of the column, by its place in the columns given, or of none beside the last one.
    Header(Option<usize>),
    /// Below the last row.
    Blank,
}

/// A menu asked for on a table: `x` and `y` are in the window, for a [`crate::context_menu`] that is a child of the root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableMenu {
    pub on: TableSpot,
    pub x: f32,
    pub y: f32,
}

/// What the user did to a table; one message type for pointer, keys and header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableInput {
    /// A row was pressed or reached with the keys.
    Select { row: usize, modifiers: Modifiers },
    /// The selection of a table with [`crate::Table::selects_many`] changes.
    Choose(SelectStep),
    /// Enter on the selected row, or a double click on a row.
    Activate(usize),
    /// A row of a table that is a [tree](crate::Table::tree) opens or closes; [`crate::TreeTableState`] does it, a
    /// [`TableState`] alone does not know of levels.
    Toggle(usize),
    /// A header was pressed.
    Sort(usize),
    /// A column separator was dragged; `width` is already at least [`MIN_COLUMN_WIDTH`]. `per_part` is what each part
    /// of a column that [grows](TableColumn::grows) got in the last frame: [`TableState`] gives the columns before
    /// this one the width they were shown with, and they grow no more.
    Resize { column: usize, width: f32, per_part: f64 },
    /// The header of a table with [`crate::Table::reorderable`] is dragged and its column belongs at the place `to`
    /// among those shown, often the one it has.
    MoveColumn { column: usize, to: usize },
    /// That header was let go after the pointer moved, maybe only by a jitter of the hand: `on_header`, the pointer still
    /// being on it, and with the column where it was this is a press and sorts, else it does not.
    DropColumn { column: usize, on_header: bool },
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
    fn begins(self) -> bool {
        let drag = self.step.drag;
        drag.started && drag.y - drag.dy >= BORDER_WIDTH
    }

    fn under(self, band: &Band) -> Range<usize> {
        let (_, top, _, height) = band.rect();
        let top = top - f64::from(BORDER_WIDTH);
        crossed(top, top + height, f64::from(self.row_height), self.count)
    }
}

/// What the application has to do after [`TableState::apply`]: re-sort its rows or open one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableOutcome {
    Changed,
    Sorted {
        column: usize,
        order: SortOrder,
    },
    Activated(usize),
    /// Show the menu of what it is on.
    Menu(TableMenu),
    /// A letter of a row's name: the names are the application's, so it hands both to [`TableState::go_to_name`].
    Typed {
        letter: char,
        at_ms: u64,
    },
}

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
    /// The columns shown, by their places in `columns`, from the first to the last; see [`crate::Table::order`].
    pub order: Vec<usize>,
    typing: TypeAhead,
    /// The order before the header held now moved its column.
    order_before: Option<Vec<usize>>,
    band: BandHold,
}

impl TableState {
    pub fn new(columns: Vec<TableColumn>) -> Self {
        Self {
            typing: TypeAhead::default(),
            order: (0..columns.len()).collect(),
            order_before: None,
            band: BandHold::default(),
            columns,
            sort: None,
            selected: None,
            chosen: MultiSelection::default(),
            reveal: 0,
        }
    }

    pub fn shows(&self, column: usize) -> bool {
        self.order.contains(&column)
    }

    /// Hides a column or brings it back, before the shown ones that come after it in `columns`. The last one shown
    /// stays: a table without columns has no header to bring them back from.
    pub fn show(&mut self, column: usize, shown: bool) {
        if shown == self.shows(column) || column >= self.columns.len() {
            return;
        }
        if shown {
            let place = self.order.iter().position(|&other| other > column);
            self.order.insert(place.unwrap_or(self.order.len()), column);
        } else if self.order.len() > 1 {
            self.order.retain(|&other| other != column);
        }
    }

    fn move_column(&mut self, column: usize, to: usize) {
        if let Some(from) = self.order.iter().position(|&other| other == column) {
            let to = to.min(self.order.len() - 1);
            if from == to {
                return;
            }
            self.order_before.get_or_insert_with(|| self.order.clone());
            self.order.remove(from);
            self.order.insert(to, column);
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

    fn choose(&mut self, step: SelectStep) {
        self.chosen.apply(step);
        self.selected = self.chosen.cursor();
        if !matches!(step, SelectStep::All { .. } | SelectStep::Nothing) {
            self.reveal += 1;
        }
    }

    /// The rows stand elsewhere now, as after a sort: the selection follows them to where `place` says (`None` for a
    /// row that is gone) and its cursor is scrolled into view.
    pub fn rows_moved(&mut self, place: impl Fn(usize) -> Option<usize>) {
        self.chosen.moved(place);
        self.band.forget();
        self.selected = self.chosen.cursor();
        self.reveal += 1;
    }

    /// Nothing is selected and the keys start anew, as when the table shows other rows.
    pub fn deselect(&mut self) {
        self.chosen = MultiSelection::default();
        self.band.forget();
        self.selected = None;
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
                TableOutcome::Menu(menu)
            }
            TableInput::Toggle(_) => TableOutcome::Changed,
            TableInput::DropBand => {
                self.band.give_up(&mut self.chosen);
                self.selected = self.chosen.cursor();
                TableOutcome::Changed
            }
            TableInput::Letter { letter, at_ms } => TableOutcome::Typed { letter, at_ms },
            TableInput::Sort(column) => self.sort(column),
            TableInput::MoveColumn { column, to } => {
                self.move_column(column, to);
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
