//! Undo and redo in plain text fields: Ctrl+Z takes back the last edit of the focused field, Ctrl+Shift+Z and Ctrl+Y
//! bring it back. Typed letters of one word are one step, and so is what a held Backspace or Delete took away. A field
//! whose text the application changed since the last edit forgets its steps, so an undo never brings back a text the
//! application has replaced. A secret has no steps at all: they would keep what was typed and erased.

use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
};

use zelazo_app::{AnyMsg, EventData};
use zelazo_behavior::TextField;
use zelazo_ir::{NodeKey, Value};

use crate::{HarnessError, cause::Reason, harness::HarnessCore, input::KeyOutcome};

const MAX_STEPS: usize = 100;
/// Bytes the steps of a field may hold; past it the oldest go, the newest stays.
const MOST_HELD: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditKind {
    /// One typed character: joins the step before it while the word goes on.
    Typing,
    /// One character taken away before the caret or after it: joins the one before it.
    Backspace,
    Delete,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cursor {
    caret: usize,
    anchor: usize,
}

impl Cursor {
    fn of(field: &TextField) -> Self {
        Self {
            caret: field.caret(),
            anchor: field.anchor(),
        }
    }
}

/// A text and the caret in it after an undo or a redo.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Restored {
    pub(crate) text: String,
    pub(crate) caret: usize,
    pub(crate) anchor: usize,
}

/// A side of a step: the caret and the fingerprint of the whole text there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Side {
    cursor: Cursor,
    text: u64,
}

impl Side {
    fn of(field: &TextField) -> Self {
        Self {
            cursor: Cursor::of(field),
            text: fingerprint(field.text()),
        }
    }
}

fn fingerprint(text: &str) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    text.hash(&mut hasher);
    hasher.finish()
}

/// One edit: at the byte `at` the text `removed` gave way to `inserted`. Only these are kept, so the steps of a long
/// text cost what was typed and not a copy of the text each.
#[derive(Debug)]
struct Step {
    at: usize,
    removed: String,
    inserted: String,
    before: Side,
    after: Side,
    kind: EditKind,
}

impl Step {
    fn new(before: &TextField, after: &TextField, kind: EditKind) -> Self {
        let (at, removed, inserted) =
            replaced_at_caret(before, after).unwrap_or_else(|| (0, before.text().to_owned(), after.text().to_owned()));
        let kind = match kind {
            EditKind::Backspace | EditKind::Delete if before.has_selection() => EditKind::Other,
            kind => kind,
        };
        Self {
            at,
            removed,
            inserted,
            before: Side::of(before),
            after: Side::of(after),
            kind,
        }
    }

    fn held(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }

    /// Takes `next` in, when it goes on with what this step did; gives it back otherwise.
    fn join(&mut self, next: Self) -> Option<Self> {
        let goes_on = next.before == self.after;
        if !goes_on || self.kind != next.kind {
            return Some(next);
        }
        match next.kind {
            EditKind::Typing
                if next.removed.is_empty()
                    && next.at == self.at + self.inserted.len()
                    && !next.inserted.contains(char::is_whitespace) =>
            {
                self.inserted.push_str(&next.inserted);
            }
            EditKind::Backspace if next.at + next.removed.len() == self.at => {
                self.removed.insert_str(0, &next.removed);
                self.at = next.at;
            }
            EditKind::Delete if next.at == self.at => self.removed.push_str(&next.removed),
            _ => return Some(next),
        }
        self.after = next.after;
        None
    }
}

/// What an edit at the caret or of the selection replaced; `None` when the text differs elsewhere too.
fn replaced_at_caret(before: &TextField, after: &TextField) -> Option<(usize, String, String)> {
    let (old, new) = (before.text(), after.text());
    let at = before.selection().start.min(after.caret());
    let kept_behind = new.len() - after.caret();
    let old_end = old.len().checked_sub(kept_behind).filter(|end| *end >= at)?;
    let around_is_kept = old.get(..at)? == new.get(..at)? && old.get(old_end..)? == new.get(after.caret()..)?;
    let removed = old.get(at..old_end)?.to_owned();
    let inserted = new.get(at..after.caret())?.to_owned();
    around_is_kept.then_some((at, removed, inserted))
}

/// `text` with `new` in the place of `old` at the byte `at`.
fn swapped(text: &str, at: usize, old: &str, new: &str) -> Option<String> {
    let (head, tail) = (text.get(..at)?, text.get(at..)?.strip_prefix(old)?);
    Some([head, new, tail].concat())
}

#[derive(Default)]
struct Steps {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

pub(crate) struct TextHistory {
    fields: BTreeMap<NodeKey, Steps>,
    most_held: usize,
}

impl Default for TextHistory {
    fn default() -> Self {
        Self {
            fields: BTreeMap::new(),
            most_held: MOST_HELD,
        }
    }
}

impl TextHistory {
    pub(crate) fn record(&mut self, key: &NodeKey, before: &TextField, after: &TextField, kind: EditKind) {
        let steps = self.fields.entry(key.clone()).or_default();
        steps.redo.clear();
        let step = Step::new(before, after, kind);
        let step = match steps.undo.last_mut() {
            Some(last) => last.join(step),
            None => Some(step),
        };
        if let Some(step) = step {
            steps.undo.push(step);
        }
        let mut held: usize = steps.undo.iter().map(Step::held).sum();
        while steps.undo.len() > 1 && (steps.undo.len() > MAX_STEPS || held > self.most_held) {
            held -= steps.undo.remove(0).held();
        }
    }

    /// What the field held before its last edit, when `current` is still the text that edit left.
    pub(crate) fn undo(&mut self, key: &NodeKey, current: &str) -> Option<Restored> {
        let steps = self.valid(key, current, |steps| steps.undo.last().map(|step| step.after))?;
        let step = steps.undo.pop()?;
        let text = swapped(current, step.at, &step.inserted, &step.removed)?;
        let Cursor { caret, anchor } = step.before.cursor;
        steps.redo.push(step);
        Some(Restored { text, caret, anchor })
    }

    /// What the field held after the edit undone last, when `current` is still the text that undo left.
    pub(crate) fn redo(&mut self, key: &NodeKey, current: &str) -> Option<Restored> {
        let steps = self.valid(key, current, |steps| steps.redo.last().map(|step| step.before))?;
        let step = steps.redo.pop()?;
        let text = swapped(current, step.at, &step.removed, &step.inserted)?;
        let Cursor { caret, anchor } = step.after.cursor;
        steps.undo.push(Step {
            kind: EditKind::Other,
            ..step
        });
        Some(Restored { text, caret, anchor })
    }

    /// The steps of `key` when the text `expected` reads from them is `current`; otherwise they are dropped.
    fn valid(&mut self, key: &NodeKey, current: &str, expected: impl Fn(&Steps) -> Option<Side>) -> Option<&mut Steps> {
        let matches = expected(self.fields.get(key)?)?.text == fingerprint(current);
        if !matches {
            self.fields.remove(key);
            return None;
        }
        self.fields.get_mut(key)
    }
}

impl HarnessCore {
    /// Ctrl+Z (`redo` false) or Ctrl+Shift+Z and Ctrl+Y (`redo` true) in the focused text field.
    pub(crate) fn undo_key(&mut self, key: &NodeKey, redo: bool) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let field = self.runtime.node().find(key).filter(|node| !node.state.read_only);
        let Some(Value::Text(current)) = field.and_then(|node| node.state.value.clone()) else {
            return Ok(KeyOutcome::Ignored);
        };
        let step = if redo {
            self.text_history.redo(key, &current)
        } else {
            self.text_history.undo(key, &current)
        };
        let Some(step) = step else {
            return Ok(KeyOutcome::Ignored);
        };
        self.runtime.ui_mut().set_caret(key, step.caret, step.anchor);
        self.show_caret(key);
        self.dirty.add(Reason::Keyboard);
        if step.text != current {
            self.dispatch(key, &EventData::Change(Value::Text(step.text)))?;
        }
        Ok(KeyOutcome::Edited)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Edits `text` with the caret at its end.
    fn edited(
        history: &mut TextHistory,
        key: &NodeKey,
        text: &str,
        kind: EditKind,
        edit: impl Fn(&mut TextField) -> bool,
    ) -> String {
        let before = TextField::new(text);
        let mut after = before.clone();
        assert!(edit(&mut after), "nothing to edit in {text:?}");
        history.record(key, &before, &after, kind);
        after.text().to_owned()
    }

    fn typed(history: &mut TextHistory, key: &NodeKey, text: &str) -> String {
        text.chars().fold(String::new(), |current, character| {
            edited(history, key, &current, EditKind::Typing, |field| {
                field.insert(&character.to_string())
            })
        })
    }

    fn text_of(restored: &Restored) -> &str {
        &restored.text
    }

    #[test]
    fn typed_words_are_one_step_each_and_come_back_with_redo() {
        let key = NodeKey::new("name");
        let mut history = TextHistory::default();
        typed(&mut history, &key, "ab cd");
        assert_eq!(history.undo(&key, "ab cd").as_ref().map(text_of), Some("ab"));
        assert_eq!(history.undo(&key, "ab").as_ref().map(text_of), Some(""));
        assert_eq!(history.undo(&key, ""), None);
        assert_eq!(history.redo(&key, "").as_ref().map(text_of), Some("ab"));
        assert_eq!(history.redo(&key, "ab").as_ref().map(text_of), Some("ab cd"));
    }

    #[test]
    fn a_text_the_application_replaced_forgets_the_steps() {
        let key = NodeKey::new("name");
        let mut history = TextHistory::default();
        typed(&mut history, &key, "abc");
        assert_eq!(history.undo(&key, "something else"), None);
        assert_eq!(history.undo(&key, "abc"), None, "the steps are gone");
    }

    #[test]
    fn a_new_edit_drops_what_could_be_redone() {
        let key = NodeKey::new("name");
        let mut history = TextHistory::default();
        typed(&mut history, &key, "a");
        assert!(history.undo(&key, "a").is_some());
        typed(&mut history, &key, "b");
        assert_eq!(history.redo(&key, "b"), None);
    }

    #[test]
    fn what_a_held_backspace_took_away_comes_back_at_once() {
        let key = NodeKey::new("name");
        let mut history = TextHistory::default();
        let long = "żółw ".repeat(MAX_STEPS);
        let text = edited(&mut history, &key, "", EditKind::Other, |field| field.insert(&long));
        let mut left = text.clone();
        while !left.is_empty() {
            left = edited(&mut history, &key, &left, EditKind::Backspace, TextField::backspace);
        }
        assert_eq!(history.undo(&key, "").as_ref().map(text_of), Some(text.as_str()));
        assert_eq!(history.undo(&key, &text).as_ref().map(text_of), Some(""));
    }

    #[test]
    fn steps_that_hold_too_much_go_from_the_oldest_and_the_newest_stays() {
        let key = NodeKey::new("name");
        let half = "x".repeat(500);
        let mut history = TextHistory {
            most_held: 2 * half.len(),
            ..TextHistory::default()
        };
        let mut text = typed(&mut history, &key, "a");
        for _ in 0..3 {
            text = edited(&mut history, &key, &text, EditKind::Other, |field| field.insert(&half));
        }
        for _ in 0..2 {
            text = history.undo(&key, &text).expect("a step that fits").text;
        }
        assert_eq!(text.len(), 1 + half.len());
        assert_eq!(history.undo(&key, &text), None, "forgotten");

        let whole = edited(&mut history, &key, &text, EditKind::Other, |field| {
            field.insert(&half.repeat(3))
        });
        assert!(history.undo(&key, &whole).is_some_and(|back| back.text == text));
    }

    #[test]
    fn a_text_set_from_elsewhere_than_the_caret_is_one_step_too() {
        let key = NodeKey::new("name");
        let mut history = TextHistory::default();
        let before = TextField::with_cursor("hello", 3, 3);
        let mut after = before.clone();
        after.select_all();
        after.insert("żó");
        history.record(&key, &before, &after, EditKind::Other);
        let restored = history.undo(&key, "żó");
        let hello = Restored {
            text: "hello".to_owned(),
            caret: 3,
            anchor: 3,
        };
        assert_eq!(restored, Some(hello));
        assert_eq!(history.redo(&key, "hello").as_ref().map(text_of), Some("żó"));
    }
}
