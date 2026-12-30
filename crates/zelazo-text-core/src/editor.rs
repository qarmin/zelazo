use std::{ops::Range, sync::Arc};

use crate::{
    buffer::{Buffer, Edit, Position},
    find::{FindCache, Query},
    history::{Change, History, Kind},
    long_lines::LongLines,
    motion::{self, Motion, next_grapheme, previous_grapheme},
    selection::{Selection, Selections},
    tabs::Tabs,
    wrap::{LineSplice, WrapCache, WrapGrid, Wraps},
};

/// A change of this many bytes, what it takes to remember its places included, is remembered as the whole text before
/// and after it instead of edit by edit.
const WHOLE_FROM: usize = 64 * 1024;

/// Text the input method is composing; it is shown at the caret but is not part of the buffer until committed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    /// Caret position inside `text`, in chars.
    pub cursor: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Editor {
    buffer: Buffer,
    selections: Selections,
    history: History,
    goal_column: Option<usize>,
    /// The x a caret moving up or down through wrapped rows aims for, in the pixels of the view that wraps them: the
    /// x it had before the first of those moves.
    row_goal: Option<f32>,
    preedit: Option<Preedit>,
    revision: u64,
    wraps: WrapCache,
    long_lines: LongLines,
    found: FindCache,
    /// What `drag_caret` extends by: the word or line a double or triple click selected; chars without one.
    granular: Option<Granular>,
    /// The revision and the carets `release` left; anything typed or moved since makes them differ.
    released: Option<(u64, Selections)>,
}

/// The unit a drag after a double or triple click selects by, and the one it started on (kept selected).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Granular {
    Word(Range<usize>),
    Line(Range<usize>),
}

impl Editor {
    pub fn new(text: &str) -> Self {
        Self {
            buffer: Buffer::new(text),
            ..Self::default()
        }
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    pub fn selections(&self) -> &Selections {
        &self.selections
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }

    /// Counts every change of the text (typing, deleting, undo, redo), so a view can tell that it must redraw.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Where the lines wrap on `grid`; counted again only after the text or the grid changed.
    pub fn wraps(&self, grid: WrapGrid) -> Arc<Wraps> {
        self.wraps.get(&self.buffer, grid, self.revision)
    }

    /// Where the tabs of `line` put its chars; kept until the text changes, for lines too long to walk in every frame.
    pub fn tabs(&self, line: usize, width: usize) -> Arc<Tabs> {
        self.long_lines.tabs((&self.buffer, self.revision), line, width)
    }

    /// The char index each row of `line` starts at when it wraps on `grid`; kept as [`Self::tabs`] are.
    pub fn row_starts(&self, line: usize, grid: WrapGrid) -> Arc<Vec<usize>> {
        self.long_lines.row_starts((&self.buffer, self.revision), line, grid)
    }

    /// Every match of `query` in the text, from the start; looked for again only after the text or the query changed. Of
    /// more than [`MOST_FOUND`](crate::MOST_FOUND) only so many.
    pub fn find(&self, query: &Query) -> Arc<[Range<usize>]> {
        self.found.get(&self.buffer, query, self.revision)
    }

    pub fn text(&self) -> String {
        self.buffer.text()
    }

    pub fn set_selections(&mut self, selections: Selections) {
        let length = self.buffer.len_chars();
        let clamped = selections
            .into_vec()
            .into_iter()
            .map(|s| Selection::new(s.anchor.min(length), s.head.min(length)))
            .collect();
        self.selections = Selections::from_vec(clamped);
        self.goal_column = None;
        self.row_goal = None;
        self.granular = None;
        self.history.seal();
    }

    /// Leaves only the carets of the selections: what Escape does to selected lines, which Tab and Shift+Tab indent, so
    /// that the next Tab can leave the editor ([`Editor::is_released`]).
    pub fn release(&mut self) {
        let carets = self.selections.iter().map(|selection| Selection::caret(selection.head));
        self.set_selections(Selections::from_vec(carets.collect()));
        self.released = Some((self.revision, self.selections.clone()));
    }

    /// Whether nothing was typed or moved since [`Editor::release`].
    pub fn is_released(&self) -> bool {
        let released = self.released.as_ref();
        released.is_some_and(|(revision, carets)| *revision == self.revision && *carets == self.selections)
    }

    /// Replaces the whole text and forgets the undo log; the caret goes to the start.
    pub fn set_text(&mut self, text: &str) {
        let (limit, revision) = (self.history.limit(), self.revision);
        *self = Self::new(text);
        self.revision = revision + 1;
        self.set_undo_limit(limit);
    }

    /// How many bytes of text the undo log may hold that are no longer in the text itself
    /// ([`UNDO_LIMIT`](crate::UNDO_LIMIT) by default). Past it the oldest steps are forgotten; the newest never is, also
    /// when it alone is larger.
    pub fn set_undo_limit(&mut self, bytes: usize) {
        self.history.set_limit(bytes);
    }

    /// Types `text` over every selection. Text with a line break is its own undo step, plain typing is merged with
    /// the typing before it.
    pub fn insert(&mut self, text: &str) {
        self.preedit = None;
        let kind = if text.contains(['\n', '\r']) {
            Kind::Other
        } else {
            Kind::Typing
        };
        let ranges = self.selections.iter().map(Selection::range).collect();
        self.replace_each(kind, ranges, text);
    }

    pub fn backspace(&mut self) {
        let ranges = self
            .selections
            .iter()
            .map(|s| {
                if s.is_caret() {
                    previous_grapheme(&self.buffer, s.head)..s.head
                } else {
                    s.range()
                }
            })
            .collect();
        self.replace_each(Kind::Deleting, ranges, "");
    }

    pub fn delete_forward(&mut self) {
        let ranges = self
            .selections
            .iter()
            .map(|s| {
                if s.is_caret() {
                    s.head..next_grapheme(&self.buffer, s.head)
                } else {
                    s.range()
                }
            })
            .collect();
        self.replace_each(Kind::Deleting, ranges, "");
    }

    pub fn delete_word_back(&mut self) {
        self.delete_words(|buffer, caret| motion::word_left(buffer, caret)..caret);
    }

    pub fn delete_word_forward(&mut self) {
        self.delete_words(|buffer, caret| caret..motion::word_right(buffer, caret));
    }

    fn delete_words(&mut self, word_at: impl Fn(&Buffer, usize) -> Range<usize>) {
        let ranges = self
            .selections
            .iter()
            .map(|s| {
                if s.is_caret() {
                    word_at(&self.buffer, s.head)
                } else {
                    s.range()
                }
            })
            .collect();
        self.replace_each(Kind::Other, ranges, "");
    }

    /// Deletes what is selected as one undo step; carets stay where they are.
    pub fn delete_selected(&mut self) {
        let ranges = self.selections.iter().map(Selection::range).collect();
        self.replace_each(Kind::Other, ranges, "");
    }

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
    /// Slint.
    pub fn drag_caret(&mut self, position: Position) {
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
        self.selections = Selections::single(Selection::new(0, self.buffer.len_chars()));
        self.goal_column = None;
        self.row_goal = None;
        self.history.seal();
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

    pub fn set_preedit(&mut self, text: &str, cursor: usize) {
        self.preedit = (!text.is_empty()).then(|| Preedit {
            text: text.to_owned(),
            cursor: cursor.min(text.chars().count()),
        });
    }

    /// Ends the composition and types the final text where the caret is.
    pub fn commit_preedit(&mut self, text: &str) {
        self.preedit = None;
        self.insert(text);
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.history.take_undo() else {
            return false;
        };
        match &step.change {
            Change::Edits(edits) => {
                for edit in edits.iter().rev() {
                    self.replace_text(edit.at..edit.at + edit.inserted.chars().count(), &edit.removed);
                }
            }
            Change::Whole { before, lines, .. } => self.restore_text(before, lines.inverse()),
        }
        self.restored(step.before.clone());
        self.history.undone(step);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.history.take_redo() else {
            return false;
        };
        match &step.change {
            Change::Edits(edits) => {
                for edit in edits {
                    self.replace_text(edit.at..edit.at + edit.removed.chars().count(), &edit.inserted);
                }
            }
            Change::Whole { after, lines, .. } => self.restore_text(after, *lines),
        }
        self.restored(step.after.clone());
        self.history.redone(step);
        true
    }

    /// Appends `count` generated lines at the end of the document as one undo step.
    pub fn append_sample_lines(&mut self, count: usize) {
        let end = self.buffer.len_chars();
        let last_line_empty = self.buffer.line_len_chars(self.buffer.len_lines() - 1) == 0;
        let first = self.buffer.len_lines() - usize::from(last_line_empty) + 1;
        let mut text = crate::sample::lines(first, count);
        if end > 0 && self.buffer.char_at(end - 1) != Some('\n') {
            text.insert(0, '\n');
        }
        let after = self.selections.clone();
        self.apply_changes(Kind::Other, &[(end..end, text)], after);
    }

    /// Every change of the buffer goes through here or `change`, so the wraps learn which lines it touched.
    fn replace_text(&mut self, range: Range<usize>, text: &str) {
        let (line, removed) = self.buffer.lines_around(range.clone());
        let lines = self.buffer.len_lines();
        self.buffer.splice(range, text);
        self.wraps.note(LineSplice {
            line,
            removed,
            inserted: (removed + self.buffer.len_lines()).saturating_sub(lines),
        });
    }

    fn restore_text(&mut self, text: &Buffer, lines: LineSplice) {
        self.buffer = text.clone();
        self.wraps.note(lines);
    }

    fn restored(&mut self, selections: Selections) {
        self.preedit = None;
        self.revision += 1;
        self.selections = selections;
        self.goal_column = None;
        self.row_goal = None;
    }

    /// Makes the changes (in order, apart from each other, in places of the text before all of them) one undo step.
    pub(crate) fn apply_changes(&mut self, kind: Kind, changes: &[(Range<usize>, impl AsRef<str>)], after: Selections) {
        self.preedit = None;
        self.granular = None;
        self.change(
            kind,
            changes.iter().map(|(range, text)| (range.clone(), text.as_ref())),
            after,
        );
    }

    /// The text gets another one, different from it only `around` some chars, as one undo step.
    pub(crate) fn replace_buffer(&mut self, new: Buffer, around: Range<usize>, after: Selections) {
        self.preedit = None;
        self.granular = None;
        self.goal_column = None;
        self.row_goal = None;
        self.revision += 1;
        let selections = std::mem::replace(&mut self.selections, after);
        let before = std::mem::replace(&mut self.buffer, new);
        let (line, removed) = before.lines_around(around);
        let lines = LineSplice {
            line,
            removed,
            inserted: (removed + self.buffer.len_lines()).saturating_sub(before.len_lines()),
        };
        self.wraps.note(lines);
        let change = Change::Whole {
            inserted: self.buffer.len_bytes(),
            after: self.buffer.clone(),
            before,
            lines,
        };
        self.history
            .record(Kind::Other, change, selections, self.selections.clone());
    }

    fn change<'a>(
        &mut self,
        kind: Kind,
        changes: impl DoubleEndedIterator<Item = (Range<usize>, &'a str)> + Clone,
        after: Selections,
    ) {
        let before = std::mem::replace(&mut self.selections, after);
        self.revision += 1;
        self.goal_column = None;
        self.row_goal = None;
        let (Some((first, _)), Some((last, _))) = (changes.clone().next(), changes.clone().next_back()) else {
            return;
        };
        let size: usize = changes
            .clone()
            .map(|(range, text)| size_of::<Edit>() + range.len() + text.len())
            .sum();
        let change = if size < WHOLE_FROM {
            Change::Edits(self.replace_remembered(changes))
        } else {
            self.replace_whole(first.start..last.end, changes)
        };
        self.history.record(kind, change, before, self.selections.clone());
    }

    fn replace_remembered<'a>(
        &mut self,
        changes: impl DoubleEndedIterator<Item = (Range<usize>, &'a str)>,
    ) -> Vec<Edit> {
        let edit = |(range, text): (Range<usize>, &str)| {
            let edit = Edit {
                at: self.buffer.clamp(range.start),
                removed: self.buffer.slice(range.clone()),
                inserted: text.to_owned(),
            };
            self.replace_text(range, text);
            edit
        };
        changes.rev().map(edit).collect()
    }

    /// The changes, all of them within `around`.
    fn replace_whole<'a>(
        &mut self,
        around: Range<usize>,
        changes: impl DoubleEndedIterator<Item = (Range<usize>, &'a str)>,
    ) -> Change {
        let before = self.buffer.clone();
        let (line, removed) = before.lines_around(around);
        let mut inserted = 0;
        for (range, text) in changes.rev() {
            self.buffer.splice(range, text);
            inserted += text.len();
        }
        let lines = LineSplice {
            line,
            removed,
            inserted: (removed + self.buffer.len_lines()).saturating_sub(before.len_lines()),
        };
        self.wraps.note(lines);
        Change::Whole {
            before,
            after: self.buffer.clone(),
            lines,
            inserted,
        }
    }

    fn replace_each(&mut self, kind: Kind, mut ranges: Vec<Range<usize>>, text: &str) {
        let mut floor = 0;
        for range in &mut ranges {
            range.start = range.start.max(floor).min(range.end);
            floor = range.end;
        }
        if text.is_empty() && ranges.iter().all(Range::is_empty) {
            return;
        }
        let inserted = text.chars().count();
        let mut shift = 0isize;
        let mut carets = Vec::with_capacity(ranges.len());
        for range in &ranges {
            let start = range.start.saturating_add_signed(shift);
            carets.push(Selection::caret(start + inserted));
            shift += inserted as isize - range.len() as isize;
        }
        let after = Selections::from_vec(carets);
        self.change(kind, ranges.iter().map(|range| (range.clone(), text)), after);
    }
}
