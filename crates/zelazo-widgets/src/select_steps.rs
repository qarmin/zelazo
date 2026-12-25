//! What presses and keys ask of a selection of many rows, the same for a table, a tree, a list and a grid.

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::SelectStep;

const SELECT_ALL: char = 'a';

/// What a press on `row`, or Space with the cursor there, does to a selection of many rows: with Ctrl the row changes
/// sides, with Shift the rows from the anchor are selected, with both they are added.
pub fn pressed_step(row: usize, modifiers: Modifiers) -> SelectStep {
    match (modifiers.ctrl, modifiers.shift) {
        (false, false) => SelectStep::Only(row),
        (true, false) => SelectStep::Toggle(row),
        (false, true) => SelectStep::Extend(row),
        (true, true) => SelectStep::ExtendKeeping(row),
    }
}

/// What a key that takes the cursor to `row` does: as a press, but with Ctrl alone only the cursor goes.
pub fn reached_step(row: usize, modifiers: Modifiers) -> SelectStep {
    if modifiers.ctrl && !modifiers.shift {
        SelectStep::Cursor(row)
    } else {
        pressed_step(row, modifiers)
    }
}

/// The keys that select without moving the cursor: Space the row it is at, Ctrl+A all of `count` rows, Ctrl+Shift+A
/// none. `None` for any other key.
pub fn select_key(key: Key, modifiers: Modifiers, cursor: Option<usize>, count: usize) -> Option<SelectStep> {
    match key {
        Key::Space => cursor
            .filter(|&row| row < count)
            .map(|row| pressed_step(row, modifiers)),
        Key::Char(letter) if modifiers.ctrl && !modifiers.is_command() && letter.eq_ignore_ascii_case(&SELECT_ALL) => {
            Some(if modifiers.shift {
                SelectStep::Nothing
            } else {
                SelectStep::All { count }
            })
        }
        _ => None,
    }
}
