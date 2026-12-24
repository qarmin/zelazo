//! Undo and redo in plain text fields: Ctrl+Z takes back the last edit of the focused field, Ctrl+Shift+Z and Ctrl+Y
//! bring it back. Typed letters of one word are one step. A field whose text the application changed since the last
//! edit forgets its steps, so an undo never brings back a text the application has replaced.

use std::collections::BTreeMap;

use zelazo_app::{AnyMsg, EventData};
use zelazo_behavior::TextField;
use zelazo_ir::{NodeKey, Value};

use crate::{HarnessError, cause::Reason, harness::HarnessCore, input::KeyOutcome};

const MAX_STEPS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditKind {
    /// One typed character: joins the step before it while the word goes on.
    Typing,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) text: String,
    pub(crate) caret: usize,
    pub(crate) anchor: usize,
}

impl Snapshot {
    pub(crate) fn of(field: &TextField) -> Self {
        Self {
            text: field.text().to_owned(),
            caret: field.caret(),
            anchor: field.anchor(),
        }
    }
}

struct Step {
    before: Snapshot,
    after: Snapshot,
    kind: EditKind,
}

#[derive(Default)]
struct Steps {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

#[derive(Default)]
pub(crate) struct TextHistory {
    fields: BTreeMap<NodeKey, Steps>,
}

impl TextHistory {
    pub(crate) fn record(&mut self, key: &NodeKey, before: Snapshot, after: Snapshot, kind: EditKind) {
        let steps = self.fields.entry(key.clone()).or_default();
        steps.redo.clear();
        let inserted = after
            .text
            .get(before.caret.min(before.anchor)..after.caret)
            .unwrap_or_default();
        let starts_word = inserted.chars().any(char::is_whitespace);
        if let Some(last) = steps.undo.last_mut()
            && kind == EditKind::Typing
            && last.kind == EditKind::Typing
            && last.after == before
            && !starts_word
        {
            last.after = after;
            return;
        }
        if steps.undo.len() == MAX_STEPS {
            steps.undo.remove(0);
        }
        steps.undo.push(Step { before, after, kind });
    }

    /// What the field held before its last edit, when `current` is still the text that edit left.
    pub(crate) fn undo(&mut self, key: &NodeKey, current: &str) -> Option<Snapshot> {
        let steps = self.valid(key, current, |steps| steps.undo.last().map(|step| &step.after))?;
        let step = steps.undo.pop()?;
        let before = step.before.clone();
        steps.redo.push(step);
        Some(before)
    }

    /// What the field held after the edit undone last, when `current` is still the text that undo left.
    pub(crate) fn redo(&mut self, key: &NodeKey, current: &str) -> Option<Snapshot> {
        let steps = self.valid(key, current, |steps| steps.redo.last().map(|step| &step.before))?;
        let step = steps.redo.pop()?;
        let after = step.after.clone();
        steps.undo.push(Step {
            kind: EditKind::Other,
            ..step
        });
        Some(after)
    }

    /// The steps of `key` when the text `expected` reads from them is `current`; otherwise they are dropped.
    fn valid(
        &mut self,
        key: &NodeKey,
        current: &str,
        expected: impl Fn(&Steps) -> Option<&Snapshot>,
    ) -> Option<&mut Steps> {
        let matches = expected(self.fields.get(key)?)?.text == current;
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

    fn snapshot(text: &str) -> Snapshot {
        Snapshot {
            text: text.to_owned(),
            caret: text.len(),
            anchor: text.len(),
        }
    }

    fn typed(history: &mut TextHistory, key: &NodeKey, text: &str) {
        let mut current = String::new();
        for character in text.chars() {
            let before = snapshot(&current);
            current.push(character);
            history.record(key, before, snapshot(&current), EditKind::Typing);
        }
    }

    #[test]
    fn typed_words_are_one_step_each_and_come_back_with_redo() {
        let key = NodeKey::new("name");
        let mut history = TextHistory::default();
        typed(&mut history, &key, "ab cd");
        let back = history.undo(&key, "ab cd").map(|step| step.text);
        assert_eq!(back.as_deref(), Some("ab"));
        let back = history.undo(&key, "ab").map(|step| step.text);
        assert_eq!(back.as_deref(), Some(""));
        assert_eq!(history.undo(&key, ""), None);
        let again = history.redo(&key, "").map(|step| step.text);
        assert_eq!(again.as_deref(), Some("ab"));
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
        history.record(&key, snapshot(""), snapshot("a"), EditKind::Other);
        assert!(history.undo(&key, "a").is_some());
        history.record(&key, snapshot(""), snapshot("b"), EditKind::Other);
        assert_eq!(history.redo(&key, "b"), None);
    }
}
