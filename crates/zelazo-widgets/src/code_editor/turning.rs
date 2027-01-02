//! Left and Right on a line with right-to-left letters: the caret goes the way the key points on the screen.

use std::ops::Range;

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{Sideways, TurningText};
use zelazo_ir::has_right_to_left;
use zelazo_text_core::Position as TextPosition;

use super::{CodeEditor, columns::place, long::LONG_LINE, wrap::Rows};
use crate::editor_input::EditorInput;

/// The line of the caret, when it has right-to-left letters and is not too long to be shaped whole.
pub(super) struct TurningLine {
    caret: TextPosition,
    text: TurningText,
    /// The selected columns, when the selection is all on this line.
    selected: Option<Range<usize>>,
    /// Several carets move by the order of the characters, each on a line of its own.
    alone: bool,
}

impl CodeEditor<'_> {
    pub(super) fn turning_line(&self, rows: &Rows) -> Option<TurningLine> {
        let line = self.caret.line;
        if self.composed().is_some() {
            return None;
        }
        let buffer = self.editor.buffer();
        let text = buffer.line_texts(line..line + 1, LONG_LINE).next()??;
        if !has_right_to_left(&text) {
            return None;
        }
        // All of its rows, as the caret may stand out of view.
        let row = |line: usize| usize::try_from(rows.first_row(line)).unwrap_or(usize::MAX);
        let (_, columns) = self.shaped(line, Some(text.clone()), rows, &(row(line)..row(line + 1)));
        let columns = columns?;
        let places = (0..=text.chars().count()).map(|column| {
            let (row, x) = place(Some(&columns), column);
            (x as f32, u32::try_from(row).unwrap_or(u32::MAX))
        });
        let base = self.cx.base_direction(&text)?;
        let selection = self.editor.selections().primary();
        let here = buffer.line_range(line);
        let inside = here.start <= selection.start() && selection.end() <= here.end;
        Some(TurningLine {
            caret: self.caret,
            text: TurningText::new(&text, places, base)?,
            selected: inside.then(|| selection.start() - here.start..selection.end() - here.start),
            alone: self.editor.selections().iter().count() == 1,
        })
    }
}

impl TurningLine {
    /// What Left or Right does; `None` for any other key.
    pub(super) fn input(&self, key: Key, modifiers: Modifiers) -> Option<EditorInput> {
        let side = match key {
            Key::Left => Sideways::Left,
            Key::Right => Sideways::Right,
            _ => return None,
        };
        if modifiers.alt || modifiers.meta {
            return None;
        }
        let extend = modifiers.shift;
        let column = if !self.alone || modifiers.ctrl {
            None
        } else if extend {
            self.text.step(self.caret.column, side)
        } else {
            self.selected.as_ref().and_then(|selected| {
                if selected.is_empty() {
                    self.text.step(self.caret.column, side)
                } else {
                    Some(self.text.end_of(selected, side))
                }
            })
        };
        Some(match column {
            Some(column) => EditorInput::Sideways {
                position: TextPosition {
                    line: self.caret.line,
                    column,
                },
                extend,
            },
            // To another line, by a word or with several carets it goes by the order of the characters.
            None => match side.along(self.text.base()) {
                Sideways::Left => EditorInput::Key(Key::Left, modifiers),
                Sideways::Right => EditorInput::Key(Key::Right, modifiers),
            },
        })
    }
}
