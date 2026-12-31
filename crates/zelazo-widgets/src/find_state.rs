use std::ops::Range;

use zelazo_app::{Key, Modifiers, Task};
use zelazo_ir::NodeKey;
use zelazo_text_core::{Editor, Query, Selection, Selections};

/// A selection longer than this, or over more than one line, is not taken as what to look for.
const LONGEST_TAKEN: usize = 200;

/// What the user did in a [`find_bar`](crate::find_bar()), or by the keys of [`find_shortcut`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FindInput {
    /// Shows the bar, with the row for replacing or without it, and looks for the selected text, if any.
    Open {
        replacing: bool,
    },
    Close,
    Text(String),
    Replacement(String),
    MatchCase(bool),
    WholeWord(bool),
    Next,
    Previous,
    /// Replaces the match that is selected and goes to the next one.
    Replace,
    ReplaceAll,
}

/// What a find input did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindOutcome {
    /// The text is another one.
    pub changed: bool,
    /// The selection went to another place: reveal it.
    pub moved: bool,
    pub closed: bool,
}

impl FindOutcome {
    /// The task an `update` returns so that a closed bar gives the keyboard back to the editor.
    pub fn into_task<Msg: Send + 'static>(self, editor_key: impl Into<NodeKey>) -> Task<Msg> {
        if self.closed {
            Task::focus(editor_key.into())
        } else {
            Task::none()
        }
    }
}

/// Looking for text in an [`Editor`]: what is looked for and what it is replaced by. Where the user is among the
/// matches is the selection of the editor, so a click elsewhere in the text goes on from there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindState {
    pub open: bool,
    /// The bar has the row for replacing.
    pub replacing: bool,
    pub query: Query,
    pub replacement: String,
    /// How many times the focus was wanted in the field of the bar, also while the bar is there already.
    asked: u64,
}

impl FindState {
    pub(crate) fn asked(&self) -> u64 {
        self.asked
    }

    pub fn apply(&mut self, editor: &mut Editor, input: FindInput) -> FindOutcome {
        let (revision, selections) = (editor.revision(), editor.selections().clone());
        let mut closed = false;
        match input {
            FindInput::Open { replacing } => {
                self.open = true;
                self.asked += 1;
                self.replacing = replacing;
                let selected = editor.selected_text();
                if !selected.is_empty() && !selected.contains('\n') && selected.chars().count() <= LONGEST_TAKEN {
                    self.query.text = selected;
                }
            }
            FindInput::Close => {
                closed = self.open;
                self.open = false;
            }
            FindInput::Text(text) => {
                self.query.text = text;
                self.stay_or_go_on(editor);
            }
            FindInput::Replacement(text) => self.replacement = text,
            FindInput::MatchCase(on) => {
                self.query.match_case = on;
                self.stay_or_go_on(editor);
            }
            FindInput::WholeWord(on) => {
                self.query.whole_word = on;
                self.stay_or_go_on(editor);
            }
            FindInput::Next => self.go_on(editor),
            FindInput::Previous => self.go_back(editor),
            FindInput::Replace => {
                let selected = editor.selections().primary().range();
                if editor.find_after(&self.query, selected.start).as_ref() == Some(&selected) {
                    let at = selected.start;
                    editor.replace_ranges(&[(selected, &self.replacement)]);
                    // From behind the new text: what was put in is not looked through again.
                    let end = at + self.replacement.chars().count();
                    editor.set_selections(Selections::caret(end));
                }
                self.stay_or_go_on(editor);
                self.leave_the_buttons(editor);
            }
            FindInput::ReplaceAll => {
                editor.replace_all(&self.query, &self.replacement);
                self.leave_the_buttons(editor);
            }
        }
        FindOutcome {
            changed: editor.revision() != revision,
            moved: *editor.selections() != selections,
            closed,
        }
    }

    /// With nothing left to replace the pressed button is disabled: the focus would stay on it, where no key is heard,
    /// not even the Escape of the bar.
    fn leave_the_buttons(&mut self, editor: &Editor) {
        if editor.find_after(&self.query, 0).is_none() {
            self.asked += 1;
        }
    }

    /// Which match the selection of the editor is, from 0; `None` also past those [`Editor::find`] lists.
    pub fn current(&self, editor: &Editor) -> Option<usize> {
        let selected = editor.selections().primary().range();
        let matches = editor.find(&self.query);
        let index = matches.partition_point(|range| range.start < selected.start);
        matches.get(index).filter(|&range| *range == selected).map(|_| index)
    }

    /// The first match that starts at the selection or after it, so it grows in place while its text is typed.
    fn stay_or_go_on(&self, editor: &mut Editor) {
        let from = editor.selections().primary().start();
        let place = editor.find_after(&self.query, from);
        select(editor, place.or_else(|| editor.find_after(&self.query, 0)));
    }

    fn go_on(&self, editor: &mut Editor) {
        let selected = editor.selections().primary().range();
        let here = editor.find_after(&self.query, selected.start);
        let place = if here.as_ref() == Some(&selected) {
            editor.find_after(&self.query, selected.end)
        } else {
            here
        };
        select(editor, place.or_else(|| editor.find_after(&self.query, 0)));
    }

    fn go_back(&self, editor: &mut Editor) {
        let from = editor.selections().primary().start();
        let place = editor.find_before(&self.query, from);
        select(editor, place.or_else(|| editor.find_before(&self.query, usize::MAX)));
    }
}

fn select(editor: &mut Editor, place: Option<Range<usize>>) {
    if let Some(range) = place {
        editor.set_selections(Selections::single(Selection::new(range.start, range.end)));
    }
}

/// The keys of finding in every desktop's editors: Ctrl+F, Ctrl+H with the row for replacing, F3 and Shift+F3. For an
/// `on_shortcut` of a node around the editor and its bar.
pub fn find_shortcut(key: Key, modifiers: Modifiers) -> Option<FindInput> {
    let plain = !modifiers.alt && !modifiers.meta;
    match key {
        Key::Char('f') if plain && modifiers.ctrl && !modifiers.shift => Some(FindInput::Open { replacing: false }),
        Key::Char('h') if plain && modifiers.ctrl && !modifiers.shift => Some(FindInput::Open { replacing: true }),
        Key::F(3) if plain && !modifiers.ctrl => Some(if modifiers.shift {
            FindInput::Previous
        } else {
            FindInput::Next
        }),
        _ => None,
    }
}

#[cfg(test)]
#[path = "find_state_tests.rs"]
mod tests;
