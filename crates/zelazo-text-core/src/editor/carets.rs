//! Moving the carets and selecting, by keys and by the pointer.

use std::ops::Range;

use super::{Editor, Granular};
use crate::{
    buffer::Position,
    motion::{self, Motion},
    selection::{Selection, Selections},
};

impl Editor {
    /// Moves every caret; with `extend` the anchor stays and the selection grows, otherwise a selection collapses to
    /// the side the motion points to (left or up: its start, right or down: its end).
    pub fn move_caret(&mut self, motion: Motion, extend: bool) {
        let mut goal = self.goal_column;
        let moved = self
            .selections
            .iter()
            .map(|s| {
                if !extend && !s.is_caret() && matches!(motion, Motion::Left | Motion::Right) {
                    let side = if motion == Motion::Left { s.start() } else { s.end() };
                    return Selection::caret(side);
                }
                let (head, remembered) = motion::apply(&self.buffer, s.head, self.goal_column, motion);
                goal = remembered;
                Selection::new(if extend { s.anchor } else { head }, head)
            })
            .collect();
        self.selections = Selections::from_vec(moved);
        self.goal_column = goal;
        self.row_goal = None;
        self.history.seal();
    }

    /// Puts the primary caret at a position (a column past the end of its line means the end of the line) and drops
    /// the other selections; with `extend` the anchor stays, which is how Shift+click and dragging select.
    pub fn place_caret(&mut self, position: Position, extend: bool) {
        let head = self.buffer.index(position);
        let anchor = if extend { self.selections.primary().anchor } else { head };
        self.set_selections(Selections::single(Selection::new(anchor, head)));
    }

    /// `place_caret` for a step to the row above or below in wrapped lines, remembering the x the steps aim for.
    pub fn place_caret_aiming(&mut self, position: Position, extend: bool, x: f32) {
        self.place_caret(position, extend);
        self.row_goal = Some(x);
    }

    /// The x a caret stepping through wrapped rows aims for, until it moves or the text changes otherwise.
    pub fn row_goal(&self) -> Option<f32> {
        self.row_goal
    }

    /// Selects the word, the run of spaces or the punctuation at a position, as a double click does; a following
    /// `drag_caret` extends by whole words.
    pub fn select_word_at(&mut self, position: Position) {
        let word = motion::word_around(&self.buffer, self.buffer.index(position));
        self.set_selections(Selections::single(Selection::new(word.start, word.end)));
        self.granular = Some(Granular::Word(word));
    }

    /// Selects the line of a position with its line break, as a triple click does; a following `drag_caret` extends
    /// by whole lines.
    pub fn select_line_at(&mut self, position: Position) {
        let line = self.line_range(position.line);
        self.set_selections(Selections::single(Selection::new(line.start, line.end)));
        self.granular = Some(Granular::Line(line));
    }

    /// The pointer moved with the button down: the selection reaches to `position`, by chars after a single click
    /// and by whole words or lines after a double or triple click, the clicked unit always kept, as in egui and
    /// Slint. Selected text that is held goes along instead.
    pub fn drag_caret(&mut self, position: Position) {
        if self.take_held(position) {
            return;
        }
        let head = self.buffer.index(position);
        let (anchor, unit) = match self.granular.clone() {
            None => return self.place_caret(position, true),
            Some(Granular::Word(anchor)) => (anchor, motion::word_around(&self.buffer, head)),
            Some(Granular::Line(anchor)) => (anchor, self.line_range(self.buffer.position(head).line)),
        };
        let selection = if head < anchor.start {
            Selection::new(anchor.end, unit.start)
        } else {
            Selection::new(anchor.start, unit.end.max(anchor.end))
        };
        let granular = self.granular.take();
        self.set_selections(Selections::single(selection));
        self.granular = granular;
    }

    /// The chars of a line with its line break.
    fn line_range(&self, line: usize) -> Range<usize> {
        let line = line.min(self.buffer.len_lines().saturating_sub(1));
        let end = if line + 1 < self.buffer.len_lines() {
            self.buffer.line_start(line + 1)
        } else {
            self.buffer.line_end(line)
        };
        self.buffer.line_start(line)..end
    }

    pub fn select_all(&mut self) {
        self.set_selections(Selections::single(Selection::new(0, self.buffer.len_chars())));
        self.selected_all = Some((self.revision, self.selections.clone()));
    }

    /// The selected text, several selections joined by a line break; empty when there are only carets.
    pub fn selected_text(&self) -> String {
        let parts: Vec<String> = self
            .selections
            .iter()
            .filter(|s| !s.is_caret())
            .map(|s| self.buffer.slice(s.range()))
            .collect();
        parts.join("\n")
    }
}
