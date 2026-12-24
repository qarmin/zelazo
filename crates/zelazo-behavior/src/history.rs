use std::{collections::VecDeque, mem};

const LIMIT: usize = 100;

/// Undo and redo of what an application edits, by whole states kept: what `QUndoStack` and egui's `Undoer` do. `S` is
/// the document (cheap to clone when its big parts are behind `Arc`), `K` says what a change was, so that a drag of
/// many small changes is one step.
#[derive(Clone, Debug)]
pub struct History<S, K = ()> {
    past: VecDeque<Kept<S>>,
    future: Vec<Kept<S>>,
    limit: usize,
    /// The kind of the last change, while the next one of the same kind belongs to the same step.
    going: Option<K>,
    /// Which state the document is in now, and which one was saved.
    now: u64,
    saved: Option<u64>,
    newest: u64,
}

#[derive(Clone, Debug)]
struct Kept<S> {
    id: u64,
    state: S,
}

impl<S, K> Default for History<S, K> {
    fn default() -> Self {
        Self::with_limit(LIMIT)
    }
}

impl<S, K> History<S, K> {
    /// Keeps at most `limit` steps, the oldest forgotten first. The state it starts with counts as saved.
    pub fn with_limit(limit: usize) -> Self {
        Self {
            past: VecDeque::new(),
            future: Vec::new(),
            limit: limit.max(1),
            going: None,
            now: 0,
            saved: Some(0),
            newest: 0,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// The step that goes on ends: the button of a drag was let go, a field was left.
    pub fn end_step(&mut self) {
        self.going = None;
    }

    /// Puts the document back as it was before the last step; false when there is none.
    pub fn undo(&mut self, document: &mut S) -> bool {
        let Some(before) = self.past.pop_back() else {
            return false;
        };
        let after = self.swap(document, before);
        self.future.push(after);
        true
    }

    /// Does the step undone last again; false when there is none, such as after a new change.
    pub fn redo(&mut self, document: &mut S) -> bool {
        let Some(after) = self.future.pop() else {
            return false;
        };
        let before = self.swap(document, after);
        self.past.push_back(before);
        true
    }

    fn swap(&mut self, document: &mut S, kept: Kept<S>) -> Kept<S> {
        self.going = None;
        Kept {
            id: mem::replace(&mut self.now, kept.id),
            state: mem::replace(document, kept.state),
        }
    }

    /// The document is on disk as it is now.
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.now);
        self.going = None;
    }

    /// Whether the document is as it was saved, also after undoing back to it: what puts the mark in a window's title.
    pub fn is_saved(&self) -> bool {
        self.saved == Some(self.now)
    }

    /// Forgets every step, as when another document was opened, which counts as saved.
    pub fn clear(&mut self) {
        *self = Self::with_limit(self.limit);
    }
}

impl<S: PartialEq, K: PartialEq> History<S, K> {
    /// The document was `before` and is `document` now; nothing is kept when they are the same. Changes of one `kind`
    /// one after another are one step until [`Self::end_step`]; without a kind each is its own.
    pub fn changed(&mut self, before: S, document: &S, kind: Option<K>) {
        if before == *document {
            return;
        }
        self.future.clear();
        self.newest += 1;
        let id = mem::replace(&mut self.now, self.newest);
        let goes_on = kind.is_some() && kind == self.going;
        self.going = kind;
        if goes_on {
            return;
        }
        self.past.push_back(Kept { id, state: before });
        if self.past.len() > self.limit {
            self.past.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Kind {
        Width,
        Height,
    }

    #[derive(Default)]
    struct Document {
        value: i32,
        history: History<i32, Kind>,
    }

    impl Document {
        fn set(&mut self, value: i32, kind: Option<Kind>) {
            let before = mem::replace(&mut self.value, value);
            self.history.changed(before, &self.value, kind);
        }

        fn undo(&mut self) -> i32 {
            self.history.undo(&mut self.value);
            self.value
        }

        fn redo(&mut self) -> i32 {
            self.history.redo(&mut self.value);
            self.value
        }
    }

    #[test]
    fn steps_are_taken_back_and_done_again_until_something_new() {
        let mut document = Document::default();
        for value in 1..=3 {
            document.set(value, None);
        }
        assert_eq!((document.undo(), document.undo()), (2, 1));
        assert_eq!(document.redo(), 2);
        document.set(9, None);
        assert!(!document.history.can_redo());
        assert_eq!((document.undo(), document.undo(), document.undo()), (2, 1, 0));
        assert!(!document.history.can_undo());
        assert_eq!(document.undo(), 0);
    }

    #[test]
    fn changes_of_one_kind_are_one_step_until_it_ends() {
        let mut document = Document::default();
        for value in 1..=5 {
            document.set(value, Some(Kind::Width));
        }
        document.set(6, Some(Kind::Height));
        document.history.end_step();
        document.set(7, Some(Kind::Height));
        assert_eq!((document.undo(), document.undo(), document.undo()), (6, 5, 0));
        document.redo();
        document.set(8, Some(Kind::Width));
        assert_eq!(document.undo(), 5, "a step does not go on after undo or redo");
    }

    #[test]
    fn a_change_to_the_same_is_no_step() {
        let mut document = Document::default();
        document.set(0, None);
        assert!(!document.history.can_undo() && document.history.is_saved());
    }

    #[test]
    fn it_knows_whether_the_document_is_as_saved() {
        let mut document = Document::default();
        document.set(1, Some(Kind::Width));
        assert!(!document.history.is_saved());
        document.history.mark_saved();
        document.set(2, Some(Kind::Width));
        assert!(!document.history.is_saved());
        assert_eq!(document.undo(), 1, "a save ends the step");
        assert!(document.history.is_saved());
        document.undo();
        assert!(!document.history.is_saved());
        document.set(1, None);
        assert!(!document.history.is_saved(), "the way back to the saved state is gone");
    }

    #[test]
    fn the_oldest_steps_are_forgotten() {
        let mut document = Document {
            history: History::with_limit(2),
            ..Document::default()
        };
        for value in 1..=5 {
            document.set(value, None);
        }
        assert_eq!((document.undo(), document.undo(), document.undo()), (4, 3, 3));
        document.history.clear();
        assert!(!document.history.can_redo() && document.history.is_saved());
    }
}
