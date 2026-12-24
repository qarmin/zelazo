//! Edits of whole lines, as code editors have them: each works on every line a selection or a caret touches, is one
//! undo step, and leaves the selections on the text they were on.

use std::ops::Range;

use crate::{
    buffer::Buffer,
    editor::Editor,
    history::Kind,
    selection::{Selection, Selections},
};

type Change = (Range<usize>, String);

/// Lines that trade places with a neighbor.
struct Move {
    /// Their chars, without the last break.
    from: Range<usize>,
    /// Behind the last break, where a selection of whole lines ends.
    past: usize,
    by: isize,
}

impl Editor {
    /// The runs of lines the selections touch, in order. A selection that ends before the first char of a line does
    /// not touch it, as a whole line selected with its break.
    fn touched_lines(&self) -> Vec<Range<usize>> {
        let buffer = self.buffer();
        let mut runs: Vec<Range<usize>> = Vec::new();
        for selection in self.selections().iter() {
            let first = buffer.position(selection.start()).line;
            let last = buffer.position(selection.end());
            let ends_before = !selection.is_caret() && last.column == 0 && last.line > first;
            let end = last.line + usize::from(!ends_before);
            match runs.last_mut() {
                Some(run) if first <= run.end => run.end = run.end.max(end),
                _ => runs.push(first..end),
            }
        }
        runs
    }

    /// Whether a selection reaches over a line break: Tab then means the lines, not a char typed over them.
    pub fn selects_lines(&self) -> bool {
        let line = |at| self.buffer().position(at).line;
        let mut selections = self.selections().iter();
        selections.any(|selection| line(selection.start()) != line(selection.end()))
    }

    /// Puts `unit` before every touched line that is not empty.
    pub fn indent_lines(&mut self, unit: &str) {
        let changes = self.edited_lines(|buffer, line| {
            let start = buffer.line_start(line);
            (buffer.line_len_chars(line) > 0).then(|| (start..start, unit.to_owned()))
        });
        self.replace_ranges(&changes);
    }

    /// Takes a tab, or up to `width` spaces, from the start of every touched line.
    pub fn unindent_lines(&mut self, width: usize) {
        let changes = self.edited_lines(|buffer, line| {
            let start = buffer.line_start(line);
            let taken = match buffer.char_at(start) {
                Some('\t') => 1,
                _ => buffer
                    .line_chars(line)
                    .take(width)
                    .take_while(|&char| char == ' ')
                    .count(),
            };
            (taken > 0).then(|| (start..start + taken, String::new()))
        });
        self.replace_ranges(&changes);
    }

    /// Puts `mark` (such as `//`) and a space before the text of every touched line, all at one column, or takes
    /// them away where every line that is not blank has them.
    pub fn toggle_comment(&mut self, mark: &str) {
        let lines: Vec<(usize, usize, String)> = self
            .touched_lines()
            .into_iter()
            .flatten()
            .filter_map(|line| {
                let text = self.buffer().line_text(line);
                let indent = text.chars().take_while(|char| char.is_whitespace()).count();
                let code: String = text.chars().skip(indent).collect();
                (!code.is_empty()).then(|| (self.buffer().line_start(line), indent, code))
            })
            .collect();
        let marked = lines.iter().all(|(.., code)| code.starts_with(mark));
        let column = lines.iter().map(|&(_, indent, _)| indent).min().unwrap_or(0);
        let length = mark.chars().count();
        let changes: Vec<Change> = lines
            .into_iter()
            .map(|(start, indent, code)| {
                if marked {
                    let spaced = code.chars().nth(length) == Some(' ');
                    let at = start + indent;
                    (at..at + length + usize::from(spaced), String::new())
                } else {
                    let at = start + column;
                    (at..at, format!("{mark} "))
                }
            })
            .collect();
        self.replace_ranges(&changes);
    }

    /// The touched lines trade places with the line above them (`up`) or below; at the edge of the text they stay.
    pub fn move_lines(&mut self, up: bool) {
        let count = self.buffer().len_lines();
        let runs: Vec<Range<usize>> = self
            .touched_lines()
            .into_iter()
            .filter(|run| if up { run.start > 0 } else { run.end < count })
            .collect();
        let buffer = self.buffer();
        let mut changes = Vec::with_capacity(runs.len());
        let mut moves: Vec<Move> = Vec::with_capacity(runs.len());
        for run in runs {
            let (first, second) = if up {
                (run.start - 1..run.start, run)
            } else {
                (run.clone(), run.end..run.end + 1)
            };
            // The break between the two stays between them, so the last line of the text needs none.
            let (start, middle) = (buffer.line_start(first.start), buffer.line_end(first.end - 1));
            let (next, end) = (buffer.line_start(second.start), buffer.line_end(second.end - 1));
            let past = if second.end < count {
                buffer.line_start(second.end)
            } else {
                end
            };
            let swapped = [next..end, middle..next, start..middle]
                .map(|part| buffer.slice(part))
                .concat();
            changes.push((start..end, swapped));
            moves.push(if up {
                Move {
                    from: next..end,
                    past,
                    by: -signed(next - start),
                }
            } else {
                Move {
                    from: start..middle,
                    past: next,
                    by: signed(end - middle),
                }
            });
        }
        let moved = |at: usize| {
            let own = moves.iter().find(|own| (own.from.start..=own.from.end).contains(&at));
            own.map_or(at, |own| at.saturating_add_signed(own.by))
        };
        // Past the break of its last line a selection has nothing of its own to move with.
        let selections = self
            .selections()
            .iter()
            .map(|selection| {
                let own = moves.iter().find(|own| own.past == selection.end());
                let end = own.map_or_else(|| selection.end(), |own| own.from.end);
                let (start, end) = (moved(selection.start()), moved(end.max(selection.start())));
                if selection.head < selection.anchor {
                    Selection::new(end, start)
                } else {
                    Selection::new(start, end)
                }
            })
            .collect();
        self.replace_ranges_selecting(&changes, Selections::from_vec(selections));
    }

    /// A copy of the touched lines under them, with the selections on it, or with `above` over them.
    pub fn duplicate_lines(&mut self, above: bool) {
        let buffer = self.buffer();
        let copies: Vec<Change> = self
            .touched_lines()
            .into_iter()
            .map(|run| {
                let range = buffer.line_start(run.start)..buffer.line_end(run.end - 1);
                let text = buffer.slice(range.clone()) + &buffer.break_after(run.end - 1);
                (range, text)
            })
            .collect();
        let selections = self
            .selections()
            .iter()
            .map(|selection| {
                let own = copies.iter().position(|(range, _)| range.end >= selection.start());
                let past = own.map_or(copies.len(), |own| own + usize::from(!above));
                let shift: usize = copies.iter().take(past).map(|(_, text)| text.chars().count()).sum();
                Selection::new(selection.anchor + shift, selection.head + shift)
            })
            .collect();
        let changes: Vec<Change> = copies
            .into_iter()
            .map(|(range, text)| (range.start..range.start, text))
            .collect();
        self.replace_ranges_selecting(&changes, Selections::from_vec(selections));
    }

    /// Takes the touched lines out with their breaks.
    pub fn delete_lines(&mut self) {
        let buffer = self.buffer();
        let count = buffer.len_lines();
        let changes: Vec<Change> = self
            .touched_lines()
            .into_iter()
            .map(|run| {
                let range = if run.end < count {
                    buffer.line_start(run.start)..buffer.line_start(run.end)
                } else {
                    // The last line has no break of its own: the one before it goes.
                    let start = run.start.checked_sub(1).map_or(0, |above| buffer.line_end(above));
                    start..buffer.len_chars()
                };
                (range, String::new())
            })
            .collect();
        self.replace_ranges(&changes);
    }

    /// A line break, and the spaces and tabs the line of the caret starts with again after it.
    pub fn insert_line_break(&mut self) {
        let buffer = self.buffer();
        let changes: Vec<Change> = self
            .selections()
            .iter()
            .map(|selection| {
                let position = buffer.position(selection.start());
                let indent = buffer
                    .line_chars(position.line)
                    .take(position.column)
                    .take_while(|char| matches!(char, ' ' | '\t'));
                let mut text = buffer.break_after(position.line);
                text.extend(indent);
                (selection.range(), text)
            })
            .collect();
        let mut shift = 0;
        let mut carets = Vec::with_capacity(changes.len());
        for (range, text) in &changes {
            shift += signed(text.chars().count()) - signed(range.len());
            carets.push(Selection::caret(range.end.saturating_add_signed(shift)));
        }
        self.replace_ranges_selecting(&changes, Selections::from_vec(carets));
    }

    fn edited_lines(&self, edit: impl Fn(&Buffer, usize) -> Option<Change>) -> Vec<Change> {
        let lines = self.touched_lines().into_iter().flatten();
        lines.filter_map(|line| edit(self.buffer(), line)).collect()
    }

    /// Replaces every range (in order and apart from each other) as one undo step; the selections stay on their text.
    pub fn replace_ranges(&mut self, changes: &[(Range<usize>, String)]) {
        let selections = self
            .selections()
            .iter()
            .map(|selection| {
                // What is put in where a selection starts comes inside it, where a caret stands goes before it.
                let start = follow(changes, selection.start(), selection.is_caret());
                let end = follow(changes, selection.end(), true);
                if selection.head < selection.anchor {
                    Selection::new(end, start)
                } else {
                    Selection::new(start, end)
                }
            })
            .collect();
        self.replace_ranges_selecting(changes, Selections::from_vec(selections));
    }

    fn replace_ranges_selecting(&mut self, changes: &[Change], after: Selections) {
        if !changes.is_empty() {
            self.apply_changes(Kind::Other, changes, after);
        }
    }
}

/// Where the place `at` of the text before `changes` is after them; with `past`, one where text is put in goes behind it.
fn follow(changes: &[Change], at: usize, past: bool) -> usize {
    let mut shift = 0;
    for (range, text) in changes {
        let length = text.chars().count();
        if range.end < at || (range.end == at && (past || !range.is_empty())) {
            shift += signed(length) - signed(range.len());
        } else if range.start < at {
            // Inside what was replaced: as far into the new text as there is of it.
            let inside = (at - range.start).min(length);
            return range.start.saturating_add_signed(shift) + inside;
        } else {
            break;
        }
    }
    at.saturating_add_signed(shift)
}

fn signed(chars: usize) -> isize {
    isize::try_from(chars).unwrap_or(isize::MAX)
}
