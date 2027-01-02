//! What the pointer does to the text: it places the caret, selects, and takes selected text to another place.

use std::{ops::Range, sync::Arc};

use zelazo_app::{DragMove, Element, PointerPress};
use zelazo_ir::{Cursor, Role, tokens::color};
use zelazo_text_core::Position as TextPosition;

use super::{
    CARET_WIDTH, CodeEditor, LineOffsets,
    columns::{Columns, Frame, is_on_part, is_on_text, place, shown_whole, text_position},
    lines::{absolute, filled},
    wrap::Rows,
};
use crate::editor_input::EditorInput;

/// How far a press on selected text goes before it takes the text along, as in the text fields.
const SLOP: f32 = 4.0;

/// The text as it was drawn when the pointer came.
#[derive(Clone)]
pub(super) struct Map {
    pub(super) frame: Frame,
    pub(super) lines: Arc<(Rows, Arc<LineOffsets>)>,
    /// What is selected, when it is one piece.
    selected: Option<Range<TextPosition>>,
    held: bool,
}

impl Map {
    fn parts(&self) -> (&Rows, &LineOffsets) {
        (&self.lines.0, &self.lines.1)
    }

    fn pressed(&self, press: &PointerPress) -> EditorInput {
        let (map, point) = (self.parts(), (press.x, press.y));
        let position = text_position(self.frame, map, point);
        let on_selected = || {
            let part = self.selected.as_ref();
            part.is_some_and(|part| is_on_part(self.frame, map, (point, position), part))
        };
        match press.clicks {
            _ if press.long_press => EditorInput::LongPress {
                position,
                on_text: is_on_text(self.frame, map, point),
            },
            0 | 1 if !press.modifiers.shift && on_selected() => EditorInput::HoldSelected(position),
            0 | 1 => EditorInput::Pointer {
                position,
                extend: press.modifiers.shift,
            },
            2 => EditorInput::SelectWord(position),
            _ => EditorInput::SelectLine(position),
        }
    }

    fn dragged(&self, drag: &DragMove) -> EditorInput {
        let (x, y) = drag.way;
        let point = if self.held && x.hypot(y) < SLOP {
            (drag.x - x, drag.y - y)
        } else {
            shown_whole(self.frame, drag)
        };
        EditorInput::Drag(text_position(self.frame, self.parts(), point))
    }
}

impl CodeEditor<'_> {
    pub(super) fn map(&self, frame: Frame, lines: Arc<(Rows, Arc<LineOffsets>)>) -> Map {
        let (selections, buffer) = (self.editor.selections(), self.editor.buffer());
        let range = selections.primary().range();
        let is_held_whole = !self.read_only && selections.len() == 1 && !range.is_empty();
        Map {
            frame,
            lines,
            selected: is_held_whole.then(|| buffer.position(range.start)..buffer.position(range.end)),
            held: self.editor.holds_selected(),
        }
    }

    /// The press of the pointer, its drag and the release on the editor's node.
    pub(super) fn heard<Msg: Clone + 'static>(
        &self,
        editor: Element<Msg>,
        map: Map,
        on_input: &Arc<impl Fn(EditorInput) -> Msg + Send + Sync + 'static>,
    ) -> Element<Msg> {
        let (on_down, on_drag, on_drop) = (Arc::clone(on_input), Arc::clone(on_input), Arc::clone(on_input));
        let drag_map = map.clone();
        let editor = editor
            .on_pointer_down(move |press| on_down(map.pressed(&press)))
            .on_drag(move |drag| on_drag(drag_map.dragged(&drag)))
            .on_drop(move |drop| {
                on_drop(EditorInput::DragDone {
                    copies: drop.held.ctrl || drop.held.alt,
                })
            })
            .drag_scrolls_at_edges();
        if !self.editor.holds_selected() {
            return editor;
        }
        let editor = editor
            .on_press(on_input(EditorInput::DragDone { copies: false }))
            .on_drag_cancel(on_input(EditorInput::DragCancelled));
        if !self.editor.moves_selected() {
            return editor;
        }
        editor.cursor(match self.editor.drop_place() {
            Some(_) => Cursor::Move,
            None => Cursor::NotAllowed,
        })
    }

    /// Where the dragged text would go, when that is on `line`.
    pub(super) fn drop_mark<Msg>(&self, line: usize, columns: Option<&Columns>) -> Option<Element<Msg>> {
        let at = self.editor.drop_place().filter(|at| at.line == line)?;
        let (row, x) = place(columns, at.column);
        let mark = Element::new(format!("{}-drop", self.key), Role::Group)
            .layout(absolute(
                self.beside(self.caret_in_sight(x)),
                self.row_top(columns, row),
                CARET_WIDTH,
                Some(self.row_height()),
            ))
            .style(filled(color::ON_SURFACE));
        Some(mark)
    }
}
