//! What presses and keys on the title of a column mean.

use std::sync::Arc;

use zelazo_app::{Element, Handler, Modifiers};
use zelazo_ir::EventKind;

use super::{Table, columns::Place};
use crate::{direction::onward_and_back_keys, table_column::MIN_COLUMN_WIDTH, table_input::TableInput};

/// How far one press of an arrow with Shift moves the edge of a column.
const WIDTH_STEP: f32 = 10.0;

impl Table<'_> {
    /// The title of the column at the place `at` of those shown, which a press sorts by, an arrow with Shift makes wider or
    /// narrower, and in a table with [`Table::reorderable`] an arrow with Alt moves.
    pub(super) fn pressable<Msg: 'static>(
        &self,
        head: Element<Msg>,
        shown: &[Place<'_>],
        at: usize,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let Some(&Place {
            index: column, width, ..
        }) = shown.get(at)
        else {
            return head;
        };
        let (onward, back) = onward_and_back_keys(self.cx);
        let (per_part, last) = (self.per_part(), shown.len() - 1);
        let moves = self.reorderable;
        let on_key = Arc::clone(on_input);
        head.forward_focus(self.key.as_str())
            .on_event(Handler::Fixed(on_input(TableInput::Sort(column))), EventKind::Press)
            .on_key(move |key, modifiers| {
                let by = match key {
                    _ if key == onward => 1.0,
                    _ if key == back => -1.0,
                    _ => return None,
                };
                let input = match modifiers {
                    Modifiers::SHIFT => TableInput::Resize {
                        column,
                        width: (width + by * WIDTH_STEP).max(MIN_COLUMN_WIDTH),
                        per_part,
                    },
                    Modifiers::ALT if moves => TableInput::PutColumn {
                        column,
                        to: if by > 0.0 {
                            (at + 1).min(last)
                        } else {
                            at.saturating_sub(1)
                        },
                    },
                    _ => return None,
                };
                Some(on_key(input))
            })
    }
}
