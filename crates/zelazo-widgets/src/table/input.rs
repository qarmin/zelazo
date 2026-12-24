//! What presses and keys on a table mean.

use std::sync::Arc;

use zelazo_app::{EventData, Handler, Key, Modifiers};
use zelazo_behavior::SelectStep;
use zelazo_ir::BORDER_WIDTH;

use super::Table;
use crate::{
    table_state::{TableInput, table_key},
    tree_state::typed_letter,
};

const SELECT_ALL: char = 'a';

/// What a press on `row`, or Space with the cursor there, does to a selection of many rows.
fn pressed(row: usize, modifiers: Modifiers) -> SelectStep {
    match (modifiers.ctrl, modifiers.shift) {
        (false, false) => SelectStep::Only(row),
        (true, false) => SelectStep::Toggle(row),
        (false, true) => SelectStep::Extend(row),
        (true, true) => SelectStep::ExtendKeeping(row),
    }
}

/// What a key that takes the cursor to `row` does to it.
fn reached(row: usize, modifiers: Modifiers) -> SelectStep {
    if modifiers.ctrl && !modifiers.shift {
        SelectStep::Cursor(row)
    } else {
        pressed(row, modifiers)
    }
}

impl Table<'_> {
    pub(super) fn key_handler<Msg: 'static>(
        &self,
        on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static {
        let (cursor, count, letters) = (self.selected, self.count, self.hears_letters);
        let many = self.chosen.is_some();
        // A selection left from when the table had more rows names none of these.
        let on_row = cursor.filter(|&row| row < count);
        let clock = self.cx.clock().clone();
        let page = (f64::from(self.rows_viewport()) / f64::from(self.rows.row)).floor() as usize;
        move |key, modifiers| {
            let input = match key {
                Key::Enter => on_row.map(TableInput::Activate),
                Key::Space if many => on_row.map(|row| TableInput::Choose(pressed(row, modifiers))),
                Key::Char(letter)
                    if many
                        && modifiers.ctrl
                        && !modifiers.is_command()
                        && letter.eq_ignore_ascii_case(&SELECT_ALL) =>
                {
                    Some(TableInput::Choose(if modifiers.shift {
                        SelectStep::Nothing
                    } else {
                        SelectStep::All { count }
                    }))
                }
                _ => table_key(key, cursor, count, page).map(|row| {
                    if many {
                        TableInput::Choose(reached(row, modifiers))
                    } else {
                        TableInput::Select { row, modifiers }
                    }
                }),
            };
            let typed = || {
                let letter = typed_letter(key, modifiers).filter(|_| letters)?;
                let at_ms = clock.now_ms();
                Some(TableInput::Letter { letter, at_ms })
            };
            input.or_else(typed).map(|input| on_input(input))
        }
    }

    /// A press anywhere on the table: a header sorts, a row is selected (a double click activates it).
    pub(super) fn pointer_handler<Msg: 'static>(
        &self,
        scroll_x: f64,
        scroll_y: f64,
        on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Handler<Msg> {
        let shown: Vec<(usize, f32, f32)> = self
            .shown()
            .iter()
            .map(|place| (place.index, place.start, place.start + place.column.width))
            .collect();
        let from_right = self.content_width_from_right();
        let (count, rows, many) = (self.count, self.rows, self.chosen.is_some());
        Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            let x = f64::from(press.x - BORDER_WIDTH) + scroll_x;
            let x = from_right.map_or(x, |width| f64::from(width) - x);
            let y = press.y - BORDER_WIDTH;
            if y < rows.header {
                let under = |&&(_, start, end): &&(usize, f32, f32)| x >= f64::from(start) && x < f64::from(end);
                let (column, ..) = shown.iter().find(under)?;
                return Some(on_input(TableInput::Sort(*column)));
            }
            let row = rows.at(y, scroll_y, count)?;
            let changes_selection = many && (press.modifiers.ctrl || press.modifiers.shift);
            Some(on_input(if press.clicks == 2 && !changes_selection {
                TableInput::Activate(row)
            } else if many {
                TableInput::Choose(pressed(row, press.modifiers))
            } else {
                TableInput::Select {
                    row,
                    modifiers: press.modifiers,
                }
            }))
        }))
    }
}
