//! Soft wrapping on a grid of columns: a row holds `columns` shown columns (a tab reaches the next multiple of
//! `tab`), a row breaks after the last run of whitespace that fits, or inside a word longer than a row, and whitespace
//! at the end of a row hangs past it instead of starting the next one.

use std::sync::{Arc, Mutex, PoisonError};

use crate::buffer::{Buffer, RopeSlice};

/// The width of a row and of a tab, in shown columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrapGrid {
    pub columns: usize,
    pub tab: usize,
}

/// Calls `on_break` with the char index each row after the first starts at.
fn breaks(chars: impl Iterator<Item = char>, grid: WrapGrid, mut on_break: impl FnMut(usize)) {
    let (columns, tab) = (grid.columns.max(1), grid.tab.max(1));
    let (mut column, mut row_char, mut row_column) = (0, 0, 0);
    let mut after_space: Option<(usize, usize)> = None;
    // Not a `for`: this way the chars of a rope are walked a piece at a time.
    chars.enumerate().for_each(|(index, character)| {
        let cells = if character == '\t' { tab - column % tab } else { 1 };
        let white = character.is_whitespace();
        if !white && index > row_char && column + cells - row_column > columns {
            let (at, at_column) = after_space.filter(|&(at, _)| at > row_char).unwrap_or((index, column));
            on_break(at);
            (row_char, row_column) = (at, at_column);
            if index > row_char && column + cells - row_column > columns {
                on_break(index);
                (row_char, row_column) = (index, column);
            }
            after_space = None;
        }
        column += cells;
        if white {
            after_space = Some((index + 1, column));
        }
    });
}

/// The char index each row of a line starts at, 0 for the first.
pub fn row_starts(chars: impl Iterator<Item = char>, grid: WrapGrid) -> Vec<usize> {
    let mut found = vec![0];
    breaks(chars, grid, |at| found.push(at));
    found
}

/// The rows of a line the index has not counted yet.
const UNCOUNTED: u32 = u32::MAX;
/// Edits kept to bring the index up to date; past this many it is counted again.
const MAX_SPLICES: usize = 1024;

fn count_rows(chars: impl Iterator<Item = char>, grid: WrapGrid) -> u32 {
    let mut rows = 1u32;
    breaks(chars, grid, |_| rows = rows.saturating_add(1));
    rows.min(UNCOUNTED - 1)
}

fn rows_of(line: RopeSlice<'_>, grid: WrapGrid) -> u32 {
    // Most lines: a char takes a byte at least, and without tabs one column.
    if line.len() <= grid.columns && !line.chunks().any(|chunk| chunk.contains('\t')) {
        return 1;
    }
    count_rows(line.chunks().flat_map(str::chars), grid)
}

/// Lines `line..line + removed` of the text became `line..line + inserted`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineSplice {
    pub(crate) line: usize,
    pub(crate) removed: usize,
    pub(crate) inserted: usize,
}

impl LineSplice {
    pub(crate) fn inverse(self) -> Self {
        Self {
            line: self.line,
            removed: self.inserted,
            inserted: self.removed,
        }
    }
}

/// The wrapped rows of every line of a buffer.
#[derive(Debug, PartialEq, Eq)]
pub struct Wraps {
    grid: WrapGrid,
    revision: u64,
    /// The rows of each line.
    counts: Vec<u32>,
    /// The first row of every `LINES_A_START`-th line, which is enough to find any with a few additions.
    starts: Vec<u64>,
    rows: u64,
}

fn next_uncounted(counts: &[u32]) -> Option<usize> {
    counts.iter().position(|&count| count == UNCOUNTED)
}

const LINES_A_START: usize = 64;

impl Wraps {
    fn of(buffer: &Buffer, grid: WrapGrid, revision: u64) -> Self {
        let counts = buffer.lines().map(|line| rows_of(line, grid)).collect();
        Self::with_counts(grid, revision, counts)
    }

    fn with_counts(grid: WrapGrid, revision: u64, counts: Vec<u32>) -> Self {
        let mut starts = Vec::with_capacity(counts.len().div_ceil(LINES_A_START));
        let mut rows = 0u64;
        for lines in counts.chunks(LINES_A_START) {
            starts.push(rows);
            rows += lines.iter().copied().map(u64::from).sum::<u64>();
        }
        Self {
            grid,
            revision,
            counts,
            starts,
            rows,
        }
    }

    /// The index after `splices`, counting only the lines they touched; `None` when they do not fit the buffer.
    fn after(&self, splices: &[LineSplice], buffer: &Buffer, revision: u64) -> Option<Self> {
        let mut counts = self.counts.clone();
        for splice in splices {
            let end = splice
                .line
                .checked_add(splice.removed)
                .filter(|&end| end <= counts.len())?;
            counts.splice(splice.line..end, std::iter::repeat_n(UNCOUNTED, splice.inserted));
        }
        if counts.len() != buffer.len_lines() {
            return None;
        }
        let mut at = 0;
        while let Some(line) = counts.get(at..).and_then(next_uncounted).map(|next| at + next) {
            at = line;
            // The rope is walked once for lines that follow each other.
            let new = counts.iter_mut().skip(line).take_while(|count| **count == UNCOUNTED);
            for (count, text) in new.zip(buffer.lines_from(line)) {
                *count = rows_of(text, self.grid);
                at += 1;
            }
            if at == line {
                return None;
            }
        }
        Some(Self::with_counts(self.grid, revision, counts))
    }

    pub fn grid(&self) -> WrapGrid {
        self.grid
    }

    pub fn rows(&self) -> u64 {
        self.rows
    }

    /// The first row of `line`; past the last line the number of rows.
    pub fn first_row(&self, line: usize) -> u64 {
        let first = line / LINES_A_START;
        let between = self.counts.get(first * LINES_A_START..line);
        match (self.starts.get(first), between) {
            (Some(start), Some(between)) => start + between.iter().copied().map(u64::from).sum::<u64>(),
            _ => self.rows,
        }
    }

    /// The line a row belongs to and the row's place in it; a row past the end is in the last line.
    pub fn line_at(&self, row: u64) -> (usize, u64) {
        let first = self.starts.partition_point(|&start| start <= row).saturating_sub(1);
        let mut line = first * LINES_A_START;
        let mut inside = row - self.starts.get(first).copied().unwrap_or(0).min(row);
        while let Some(&count) = self.counts.get(line)
            && inside >= u64::from(count)
            && line + 1 < self.counts.len()
        {
            inside -= u64::from(count);
            line += 1;
        }
        (line, inside)
    }
}

#[derive(Debug, Default)]
struct Kept {
    wraps: Option<Arc<Wraps>>,
    /// The edits since `wraps` was counted.
    splices: Vec<LineSplice>,
}

/// The wraps of the last grid asked and the edits since, so the next ask counts only the lines they touched. A clone
/// starts empty.
#[derive(Debug, Default)]
pub(crate) struct WrapCache(Mutex<Kept>);

impl Clone for WrapCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl WrapCache {
    pub(crate) fn note(&mut self, splice: LineSplice) {
        let kept = self.0.get_mut().unwrap_or_else(PoisonError::into_inner);
        if kept.wraps.is_none() {
            return;
        }
        if kept.splices.len() >= MAX_SPLICES {
            *kept = Kept::default();
            return;
        }
        kept.splices.push(splice);
    }

    pub(crate) fn get(&self, buffer: &Buffer, grid: WrapGrid, revision: u64) -> Arc<Wraps> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let updated = match kept.wraps.as_ref() {
            Some(wraps) if wraps.grid == grid && wraps.revision == revision => return Arc::clone(wraps),
            Some(wraps) if wraps.grid == grid => wraps.after(&kept.splices, buffer, revision),
            _ => None,
        };
        let wraps = Arc::new(updated.unwrap_or_else(|| Wraps::of(buffer, grid, revision)));
        *kept = Kept {
            wraps: Some(Arc::clone(&wraps)),
            splices: Vec::new(),
        };
        wraps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: WrapGrid = WrapGrid { columns: 10, tab: 4 };

    fn starts(text: &str) -> Vec<usize> {
        row_starts(text.chars(), GRID)
    }

    #[test]
    fn a_row_breaks_after_the_last_whitespace_that_fits_and_inside_a_word_longer_than_a_row() {
        assert_eq!(starts("short"), [0]);
        assert_eq!(starts("0123456789"), [0]);
        assert_eq!(starts("hello world again"), [0, 6, 12]);
        assert_eq!(starts("abcdefghijklmnopqrstuvwxy"), [0, 10, 20]);
        assert_eq!(starts("ab abcdefghijklmnop"), [0, 3, 13]);
    }

    #[test]
    fn whitespace_at_the_end_of_a_row_hangs_and_tabs_count_to_their_stop() {
        assert_eq!(starts("0123456789      x"), [0, 16]);
        assert_eq!(starts("a\t\tbcdefg"), [0, 3]);
    }

    #[test]
    fn rows_of_every_line_are_counted_and_found_back() {
        let buffer = Buffer::new("hello world again\nshort\n\nabcdefghijklmnopqrstuvwxy");
        let wraps = Wraps::of(&buffer, GRID, 0);
        assert_eq!(wraps.rows(), 3 + 1 + 1 + 3);
        assert_eq!(
            (0..4).map(|line| wraps.first_row(line)).collect::<Vec<_>>(),
            [0, 3, 4, 5]
        );
        assert_eq!(wraps.line_at(2), (0, 2));
        assert_eq!(wraps.line_at(4), (2, 0));
        assert_eq!(wraps.line_at(7), (3, 2));
        assert_eq!(wraps.line_at(99), (3, 94));
    }

    #[test]
    fn rows_of_many_lines_are_found_as_by_adding_them_up() {
        let lines: Vec<String> = (0..200).map(|line| "ab\tc ".repeat(line * 7 % 11)).collect();
        for count in [63, 64, 65, 128, 200] {
            let wraps = Wraps::of(&Buffer::new(&lines[..count].join("\n")), GRID, 0);
            let mut row = 0;
            for (line, text) in lines[..count].iter().enumerate() {
                assert_eq!(wraps.first_row(line), row, "{line} of {count}");
                for inside in 0..starts(text).len() as u64 {
                    assert_eq!(wraps.line_at(row + inside), (line, inside), "of {count}");
                }
                row += starts(text).len() as u64;
            }
            assert_eq!(
                (wraps.first_row(count), wraps.first_row(999), wraps.rows()),
                (row, row, row)
            );
        }
    }

    #[test]
    fn the_cache_is_kept_for_the_same_text_and_grid_only() {
        let buffer = Buffer::new("hello world again");
        let cache = WrapCache::default();
        let first = cache.get(&buffer, GRID, 1);
        assert!(Arc::ptr_eq(&first, &cache.get(&buffer, GRID, 1)));
        assert!(!Arc::ptr_eq(&first, &cache.get(&buffer, GRID, 2)));
        let wider = WrapGrid { columns: 40, tab: 4 };
        assert_eq!(cache.get(&buffer, wider, 2).rows(), 1);
    }

    #[test]
    fn edits_counted_line_by_line_give_the_index_counted_from_scratch() {
        let mut editor = crate::Editor::new("hello world again\nshort\r\n\nabcdefghijklmnopqrstuvwxy\n");
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % below.max(1) as u64).unwrap_or(0)
        };
        let pieces = ["a", " ", "\n", "\r", "\r\n", "word word ", "\t", "xxxxxxxxxxxxxx", ""];
        for step in 0..400 {
            let length = editor.buffer().len_chars();
            let start = next(length + 1);
            let end = (start + next(6)).min(length);
            let piece = pieces[next(pieces.len())];
            editor.set_selections(crate::Selections::single(crate::Selection::new(start, end)));
            match next(4) {
                0 => editor.backspace(),
                1 if step % 7 == 0 => {
                    editor.undo();
                }
                _ => editor.insert(piece),
            }
            let incremental = editor.wraps(GRID);
            let fresh = Wraps::of(editor.buffer(), GRID, editor.revision());
            assert_eq!(incremental.counts, fresh.counts, "step {step}: {:?}", editor.text());
            assert_eq!(incremental.starts, fresh.starts, "step {step}");
        }
    }
}
