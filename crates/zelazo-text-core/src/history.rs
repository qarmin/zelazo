use std::collections::VecDeque;

use crate::{
    buffer::{Buffer, Edit},
    selection::Selections,
    wrap::LineSplice,
};

/// What kind of change a group holds; consecutive typing (or consecutive deleting) is merged into one undo step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Typing,
    Deleting,
    Other,
}

/// How many bytes of text only the undo log still holds, unless [`Editor::set_undo_limit`](crate::Editor::set_undo_limit)
/// says otherwise.
pub const UNDO_LIMIT: usize = 256 * 1024 * 1024;

/// What a step did to the text.
#[derive(Clone, Debug)]
pub(crate) enum Change {
    /// In the order they were made.
    Edits(Vec<Edit>),
    /// The text on both sides of a large change, which share what they have in common with each other and with the text
    /// of the editor: nothing is copied to remember it, undo it or do it again.
    Whole {
        before: Buffer,
        after: Buffer,
        lines: LineSplice,
        /// Bytes of the text after it that are not shared with the one before.
        inserted: usize,
    },
}

impl Change {
    /// The bytes that are in memory only for this step to be undone.
    fn held(&self) -> usize {
        match self {
            Self::Edits(edits) => edits
                .iter()
                .map(|edit| size_of::<Edit>() + edit.removed.len() + edit.inserted.len())
                .sum(),
            Self::Whole {
                before,
                after,
                inserted,
                ..
            } => (before.len_bytes() + inserted).saturating_sub(after.len_bytes()),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Group {
    kind: Kind,
    pub(crate) change: Change,
    pub(crate) before: Selections,
    pub(crate) after: Selections,
    held: usize,
}

/// The undo log: groups of edits with the selections around them, so undoing restores the caret as well as the text.
#[derive(Clone, Debug)]
pub struct History {
    undo: VecDeque<Group>,
    redo: Vec<Group>,
    sealed: bool,
    held: usize,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            sealed: false,
            held: 0,
            limit: UNDO_LIMIT,
        }
    }
}

impl History {
    /// Records one change. It joins the previous group when both are the same coalescing kind, the caret did not
    /// move in between and nobody called [`History::seal`].
    pub(crate) fn record(&mut self, kind: Kind, change: Change, before: Selections, after: Selections) {
        self.redo.clear();
        let held = change.held();
        self.held += held;
        let joined = match (self.undo.back_mut(), change) {
            (Some(last), Change::Edits(edits))
                if !self.sealed && kind != Kind::Other && last.kind == kind && last.after == before =>
            {
                last.join(edits, held, after)
            }
            (_, change) => Some((change, after)),
        };
        if let Some((change, after)) = joined {
            self.sealed = false;
            self.undo.push_back(Group {
                kind,
                change,
                before,
                after,
                held,
            });
        }
        self.keep_to_limit();
    }

    /// The oldest steps go; the newest stays however large it is.
    fn keep_to_limit(&mut self) {
        while self.held > self.limit && self.undo.len() > 1 {
            let oldest = self.undo.pop_front();
            self.held -= oldest.map_or(0, |group| group.held);
        }
    }

    pub(crate) fn set_limit(&mut self, bytes: usize) {
        self.limit = bytes;
        self.keep_to_limit();
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The bytes of text that only the steps to undo still hold.
    pub fn held_bytes(&self) -> usize {
        self.held
    }

    /// Ends the current group: the next change starts a new undo step even if it is the same kind.
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    /// Whether the last change was typing or deleting that the next letter would join.
    pub fn is_typing(&self) -> bool {
        !self.sealed && self.undo.back().is_some_and(|last| last.kind != Kind::Other)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_steps(&self) -> usize {
        self.undo.len()
    }

    /// The step to undo; [`Self::undone`] takes it back.
    pub(crate) fn take_undo(&mut self) -> Option<Group> {
        let group = self.undo.pop_back()?;
        self.held -= group.held;
        Some(group)
    }

    pub(crate) fn undone(&mut self, group: Group) {
        self.redo.push(group);
        self.sealed = true;
    }

    /// The step to do again; [`Self::redone`] takes it back.
    pub(crate) fn take_redo(&mut self) -> Option<Group> {
        self.redo.pop()
    }

    pub(crate) fn redone(&mut self, group: Group) {
        self.held += group.held;
        self.undo.push_back(group);
        self.sealed = true;
    }
}

impl Group {
    /// Takes the edits into this step, or gives them back when it keeps whole texts.
    fn join(&mut self, more: Vec<Edit>, held: usize, after: Selections) -> Option<(Change, Selections)> {
        let Change::Edits(edits) = &mut self.change else {
            return Some((Change::Edits(more), after));
        };
        edits.extend(more);
        self.held += held;
        self.after = after;
        None
    }
}
