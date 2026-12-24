use crate::{buffer::Edit, selection::Selections};

/// What kind of change a group holds; consecutive typing (or consecutive deleting) is merged into one undo step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Typing,
    Deleting,
    Other,
}

#[derive(Clone, Debug)]
struct Group {
    kind: Kind,
    edits: Vec<Edit>,
    before: Selections,
    after: Selections,
}

/// The undo log: groups of edits with the selections around them, so undoing restores the caret as well as the text.
#[derive(Clone, Debug, Default)]
pub struct History {
    undo: Vec<Group>,
    redo: Vec<Group>,
    sealed: bool,
}

impl History {
    /// Records one change. It joins the previous group when both are the same coalescing kind, the caret did not
    /// move in between and nobody called [`History::seal`].
    pub fn record(&mut self, kind: Kind, edits: Vec<Edit>, before: Selections, after: Selections) {
        if edits.is_empty() {
            return;
        }
        self.redo.clear();
        if let Some(last) = self.undo.last_mut() {
            let joins = !self.sealed && kind != Kind::Other && last.kind == kind && last.after == before;
            if joins {
                last.edits.extend(edits);
                last.after = after;
                return;
            }
        }
        self.sealed = false;
        self.undo.push(Group {
            kind,
            edits,
            before,
            after,
        });
    }

    /// Ends the current group: the next change starts a new undo step even if it is the same kind.
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    /// Whether the last change was typing or deleting that the next letter would join.
    pub fn is_typing(&self) -> bool {
        !self.sealed && self.undo.last().is_some_and(|last| last.kind != Kind::Other)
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

    /// The edits that undo the last group, in the order to apply them, and the selections to restore.
    pub(crate) fn pop_undo(&mut self) -> Option<(Vec<Edit>, Selections)> {
        let group = self.undo.pop()?;
        let edits = group.edits.iter().rev().map(Edit::inverse).collect();
        let restore = group.before.clone();
        self.redo.push(group);
        self.sealed = true;
        Some((edits, restore))
    }

    pub(crate) fn pop_redo(&mut self) -> Option<(Vec<Edit>, Selections)> {
        let group = self.redo.pop()?;
        let edits = group.edits.clone();
        let restore = group.after.clone();
        self.undo.push(group);
        self.sealed = true;
        Some((edits, restore))
    }
}
