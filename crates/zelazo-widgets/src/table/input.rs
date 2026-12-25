//! What presses and keys on a table mean.

use std::sync::Arc;

use zelazo_app::{EventData, Handler, Key, Modifiers};
use zelazo_behavior::SelectStep;
use zelazo_ir::{BORDER_WIDTH, Shown};

use super::Table;
use crate::{
    select_steps::{pressed_step, reached_step, select_key},
    table_state::{TableInput, table_key},
    tree_state::typed_letter,
};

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
            let chosen = many.then(|| select_key(key, modifiers, cursor, count)).flatten();
            if let Some(step) = chosen {
                return Some(on_input(TableInput::Choose(step)));
            }
            let input = match key {
                Key::Enter => on_row.map(TableInput::Activate),
                _ => table_key(key, cursor, count, page).map(|row| {
                    if many {
                        TableInput::Choose(reached_step(row, modifiers))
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
            .map(|place| (place.index, place.start, place.start + place.width))
            .collect();
        let from_right = self.content_width_from_right();
        let (count, rows, many) = (self.count, self.rows, self.chosen.is_some());
        let hears_band = self.hears_band();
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
            let changes_selection = many && (press.modifiers.ctrl || press.modifiers.shift);
            let Some(row) = rows.at(y, scroll_y, count) else {
                let clears = hears_band && !changes_selection;
                return clears.then(|| on_input(TableInput::Choose(SelectStep::Nothing)));
            };
            Some(on_input(if press.clicks == 2 && !changes_selection {
                TableInput::Activate(row)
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
        if self.disabled || self.held_band().is_some() {
            return None;
        }
        let (_, y) = self.cx.pointer_over(&self.key)?;
        let row = self.rows.at(y - BORDER_WIDTH, scroll_y, self.count)?;
        let shown = if self.cx.is_pressed(&self.key) {
            Shown::Pressed
        } else {
            Shown::Hovered
        };
        Some((row, shown))
    }
}
