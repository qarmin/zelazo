//! What presses and keys on a table mean.

use std::sync::Arc;

use zelazo_app::{EventData, Handler, Key, Modifiers, PointerPress, ScrollOffset};
use zelazo_behavior::SelectStep;
use zelazo_ir::{BORDER_WIDTH, Shown};

use super::{Rows, Table};
use crate::{
    cell_selection::Cell,
    direction::onward_and_back_keys,
    held_parents::HeldParents,
    row_drop::RowCarry,
    select_steps::{pressed_step, reached_step, select_key},
    table_input::{TableInput, TableSpot},
    table_state::table_key,
    tree_state::{TreeInput, TreeKeys, typed_letter},
};

impl Table<'_> {
    pub(super) fn key_handler<Msg: 'static>(
        &self,
        on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static {
        let (cursor, count, letters) = (self.selected, self.count, self.hears_letters);
        let many = self.selects_any_number();
        let levels = self.tree.map(|tree| TreeKeys::new(tree.rows, cursor));
        let (onward_key, back_key) = onward_and_back_keys(self.cx);
        // A selection left from when the table had more rows names none of these.
        let on_row = cursor.filter(|&row| row < count);
        let clock = self.cx.clock().clone();
        let page = (f64::from(self.rows_viewport()) / f64::from(self.rows.row)).floor() as usize;
        let page = page.saturating_sub(self.held.len());
        let of_cells = self.cell_key_handler();
        move |key, modifiers| {
            if let Some(of_cells) = &of_cells {
                return of_cells(key, modifiers).map(|input| on_input(input));
            }
            let chosen = many.then(|| select_key(key, modifiers, cursor, count)).flatten();
            if let Some(step) = chosen {
                return Some(on_input(TableInput::Choose(step)));
            }
            let opens = levels.and_then(|levels| {
                let key = match key {
                    _ if key == onward_key => Key::Right,
                    _ if key == back_key => Key::Left,
                    Key::Space => key,
                    _ => return None,
                };
                levels.input(key, page)
            });
            let reaches = |row| {
                if many {
                    TableInput::Choose(reached_step(row, modifiers))
                } else {
                    TableInput::Select { row, modifiers }
                }
            };
            let input = match key {
                _ if opens.is_some() => opens.and_then(|input| match input {
                    TreeInput::Toggle(row) => Some(TableInput::Toggle(row)),
                    TreeInput::Select(row) => Some(reaches(row)),
                    _ => None,
                }),
                Key::Enter => on_row.map(TableInput::Activate),
                _ => table_key(key, cursor, count, page).map(reaches),
            };
            let typed = || {
                let letter = typed_letter(key, modifiers).filter(|_| letters)?;
                let at_ms = clock.now_ms();
                Some(TableInput::Letter { letter, at_ms })
            };
            input.or_else(typed).map(|input| on_input(input))
        }
    }

    pub(super) fn spots(&self, scroll: ScrollOffset) -> Spots {
        Spots {
            columns: self
                .shown()
                .iter()
                .map(|place| (place.index, place.at, place.at + place.width))
                .collect(),
            still: self.shown().iter().take_while(|place| place.frozen).count(),
            from_right: self.content_width_from_right(),
            count: self.count,
            rows: self.rows,
            held: self.held.clone(),
            scroll,
        }
    }

    /// A press on the rows: one is selected (a double click activates it). The titles hear theirs themselves.
    pub(super) fn pointer_handler<Msg: 'static>(
        &self,
        spots: Arc<Spots>,
        on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Handler<Msg> {
        let many = self.selects_any_number();
        let openers = self.openers(spots.scroll.y);
        let hears_band = self.hears_band();
        let together = self.carried_together(spots.scroll.y);
        let of_cells = self.cell_press_handler(Arc::clone(&spots));
        Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            if let Some(of_cells) = &of_cells {
                return of_cells(press).map(|input| on_input(input));
            }
            let changes_selection = many && (press.modifiers.ctrl || press.modifiers.shift);
            let row = match spots.at(press) {
                TableSpot::Header(_) => return None,
                TableSpot::Row(row) => row,
                TableSpot::Blank => {
                    let clears = hears_band && !changes_selection;
                    return clears.then(|| on_input(TableInput::Choose(SelectStep::Nothing)));
                }
            };
            let x = spots.x(press.x);
            let held = spots.held.get(row).zip(openers.as_ref());
            if held.is_some_and(|(parent, openers)| openers.hit_held(parent, x)) {
                return Some(on_input(TableInput::CloseHeld(row)));
            }
            if openers.as_ref().is_some_and(|openers| openers.hit(row, x)) {
                return Some(on_input(TableInput::Toggle(row)));
            }
            Some(on_input(if press.clicks == 2 && !changes_selection {
                TableInput::Activate(row)
            } else if !changes_selection && together.contains(&row) {
                TableInput::Carry(RowCarry::Hold(row))
            } else if many {
                TableInput::Choose(pressed_step(row, press.modifiers))
            } else {
                TableInput::Select {
                    row,
                    modifiers: press.modifiers,
                }
            }))
        }))
    }

    /// The row under the pointer and whether a press is down on it, shown with the theme's `-hover` and `-pressed`
    /// colors; the rows themselves do not hear the pointer, the table does.
    pub(super) fn touched_row(&self, scroll_y: f64) -> Option<(usize, Shown)> {
        if self.disabled || self.cells.is_some() || self.held_band().is_some() || self.takes_something() {
            return None;
        }
        let (rows, count, held) = (self.rows, self.count, self.held.clone());
        let row = self.cx.pointed_part(&self.key, move |_, y| {
            rows.at_or_held(y - BORDER_WIDTH, scroll_y, count, &held)
        })?;
        let shown = if self.cx.is_pressed(&self.key) {
            Shown::Pressed
        } else {
            Shown::Hovered
        };
        Some((row, shown))
    }
}

/// Where the columns and the rows of a table are, for the handlers of its presses.
pub(super) struct Spots {
    /// Its place in the columns of the application, where it begins and where it ends.
    columns: Vec<(usize, f32, f32)>,
    /// How many of them stand still, over the others.
    still: usize,
    from_right: Option<f32>,
    count: usize,
    rows: Rows,
    held: HeldParents,
    scroll: ScrollOffset,
}

impl Spots {
    /// How far a place of the table is from the edge the text runs from, in the scrolled content.
    fn x(&self, x: f32) -> f64 {
        let x = f64::from(x - BORDER_WIDTH) + self.scroll.x;
        self.from_right.map_or(x, |width| f64::from(width) - x)
    }

    /// The column under a press, by its place in the columns of the application.
    pub(super) fn column(&self, press: &PointerPress) -> Option<usize> {
        let x = self.x(press.x);
        // Those that stand still come first, and lie over the others.
        let under = |&&(_, start, end): &&(usize, f32, f32)| x >= f64::from(start) && x < f64::from(end);
        self.columns.iter().find(under).map(|&(column, ..)| column)
    }

    pub(super) fn scroll_y(&self) -> f64 {
        self.scroll.y
    }

    /// The row at a height of the table, its border included.
    pub(super) fn row_at(&self, y: f32) -> Option<usize> {
        self.rows
            .at_or_held(y - BORDER_WIDTH, self.scroll.y, self.count, &self.held)
    }

    pub(super) fn is_row(&self, y: f32) -> bool {
        self.rows.at(y - BORDER_WIDTH, self.scroll.y, self.count).is_some()
    }

    /// The cell of one of `columns` nearest to a place, which may be outside of the table.
    pub(super) fn nearest_cell(&self, x: f32, y: f32, columns: &[usize]) -> Option<Cell> {
        let down = (f64::from(y - BORDER_WIDTH - self.rows.head()) + self.scroll.y) / f64::from(self.rows.row);
        let row = (down.max(0.0) as usize).min(self.count.checked_sub(1)?);
        let x = self.x(x);
        let edge = self.still.checked_sub(1).and_then(|last| self.columns.get(last));
        let edge = edge.map_or(f64::MIN, |&(.., end)| f64::from(end));
        let away = |&(at, &(_, start, end)): &(usize, &(usize, f32, f32))| {
            let start = if at < self.still {
                f64::from(start)
            } else {
                f64::from(start).max(edge)
            };
            (start - x).max(x - f64::from(end).max(start)).max(0.0)
        };
        let shown = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, (column, ..))| columns.contains(column));
        let (_, &(column, ..)) = shown.min_by(|a, b| away(a).total_cmp(&away(b)))?;
        Some(Cell { row, column })
    }

    pub(super) fn at(&self, press: &PointerPress) -> TableSpot {
        let y = press.y - BORDER_WIDTH;
        if y < self.rows.header {
            return TableSpot::Header(self.column(press));
        }
        if y < self.rows.head() {
            return TableSpot::Header(None);
        }
        match self.row_at(press.y) {
            Some(row) => TableSpot::Row(row),
            None => TableSpot::Blank,
        }
    }
}
