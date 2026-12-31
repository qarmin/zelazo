use std::sync::{Arc, Mutex, PoisonError};

use crate::{
    buffer::Buffer,
    tabs::Tabs,
    wrap::{WrapGrid, row_starts},
};

/// More lines than this are not on screen together; past it the oldest answer goes.
const MOST_KEPT: usize = 128;

#[derive(Debug)]
struct Kept<What, Value> {
    revision: u64,
    found: Vec<(usize, What, Arc<Value>)>,
}

impl<What: PartialEq, Value> Kept<What, Value> {
    fn get(&mut self, revision: u64, (line, what): (usize, What), find: impl FnOnce() -> Value) -> Arc<Value> {
        if self.revision != revision {
            self.found.clear();
            self.revision = revision;
        }
        let known = self.found.iter().find(|(of, kind, _)| *of == line && *kind == what);
        if let Some((.., value)) = known {
            return Arc::clone(value);
        }
        if self.found.len() >= MOST_KEPT {
            self.found.remove(0);
        }
        let value = Arc::new(find());
        self.found.push((line, what, Arc::clone(&value)));
        value
    }
}

impl<What, Value> Default for Kept<What, Value> {
    fn default() -> Self {
        Self {
            revision: 0,
            found: Vec::new(),
        }
    }
}

/// What a view asks about the same long lines in every frame and what takes a walk through the whole line, kept until
/// the text changes. A clone starts empty.
#[derive(Debug, Default)]
pub(crate) struct LongLines {
    tabs: Mutex<Kept<usize, Tabs>>,
    rows: Mutex<Kept<WrapGrid, Vec<usize>>>,
}

impl Clone for LongLines {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl LongLines {
    pub(crate) fn tabs(&self, (buffer, revision): (&Buffer, u64), line: usize, width: usize) -> Arc<Tabs> {
        let mut kept = self.tabs.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(revision, (line, width), || Tabs::of_line(buffer, line, width))
    }

    pub(crate) fn row_starts(
        &self,
        (buffer, revision): (&Buffer, u64),
        line: usize,
        grid: WrapGrid,
    ) -> Arc<Vec<usize>> {
        let mut kept = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(revision, (line, grid), || row_starts(buffer.line_chars(line), grid))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Editor, WrapGrid};

    #[test]
    fn what_is_kept_of_a_line_follows_the_text_and_the_grid() {
        let mut editor = Editor::new("one\na\tb two");
        let grid = |columns| WrapGrid { columns, tab: 4 };
        assert_eq!(editor.tabs(1, 4).shown(2), 4);
        assert_eq!(editor.tabs(1, 8).shown(2), 8);
        assert_eq!(*editor.row_starts(1, grid(6)), [0, 4]);
        assert_eq!(*editor.row_starts(1, grid(20)), [0]);
        assert!(std::sync::Arc::ptr_eq(&editor.tabs(1, 4), &editor.tabs(1, 4)));
        editor.insert("\n");
        assert_eq!(editor.tabs(1, 4).shown(2), 2, "the lines moved down");
        assert_eq!(*editor.row_starts(2, grid(6)), [0, 4]);
    }
}
