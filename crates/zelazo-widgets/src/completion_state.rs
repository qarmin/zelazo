//! The word at the caret of a text field, what it could be completed to, and which suggestion is marked.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
};

use zelazo_app::{Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_text_core::{Editor, Position, is_line_break};

use crate::fuzzy::{fuzzy_match, has_letters};

/// A text offered for the word at the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// What the word becomes.
    pub insert: String,
    /// Shown muted after it: what kind of a thing it is, or what it does.
    pub note: Option<String>,
}

impl Suggestion {
    pub fn new(insert: impl Into<String>) -> Self {
        Self {
            insert: insert.into(),
            note: None,
        }
    }

    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// A longer word before the caret of a code editor is not completed.
const LONGEST_WORD: usize = 200;
/// How many chars around the caret `words_around` reads at most, where the lines are very long.
const MOST_AROUND: usize = 200_000;

/// The part of a word before the caret, which suggestions are asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionQuery {
    /// The key of the text field.
    pub field: String,
    /// May be empty when the user asked for the list (Ctrl+Space).
    pub word: String,
    /// The line it is in; 0 in a `text_input` and a `text_area`, whose text is taken as a whole.
    pub line: usize,
    /// Its chars in the text, or in that line of a code editor.
    pub range: Range<usize>,
    /// Whether typing or deleting left the caret here. Where the arrows or the pointer put it the list comes only with
    /// Ctrl+Space, or it would take the next arrow for itself.
    pub typed: bool,
}

/// The letters of a word in most languages and most code: a query over other ones (`/` for commands, `@` for people)
/// brings its own.
#[inline]
pub fn is_word_char(char: char) -> bool {
    char.is_alphanumeric() || char == '_'
}

impl CompletionQuery {
    /// The word before the caret of the `text_input` or `text_area` with this key, which shows `text`. `None` when it
    /// has no focus, some text is selected in it or an input method composes there.
    pub fn in_text(cx: &ViewCx, key: &str, text: &str, is_word: impl Fn(char) -> bool) -> Option<Self> {
        let cursor = cx.caret(key)?;
        if cursor.caret != cursor.anchor || cx.composition(key).is_some() {
            return None;
        }
        Self::before(key, text.get(..cursor.caret)?, 0, cx.is_typing_in(key), is_word)
    }

    /// [`CompletionQuery::in_text`] for the `code_editor` with this key.
    pub fn in_editor(cx: &ViewCx, key: &str, editor: &Editor, is_word: impl Fn(char) -> bool) -> Option<Self> {
        cx.caret(key)?;
        let selection = editor.selections().primary();
        if editor.selections().len() != 1 || !selection.is_caret() || editor.preedit().is_some() {
            return None;
        }
        let Position { line, column } = editor.buffer().position(selection.head);
        // Only the end of what is before the caret: the line may be of any length.
        let near = column.min(LONGEST_WORD + 1);
        let before = editor.buffer().slice(selection.head - near..selection.head);
        let word = last_word(&before, is_word)?;
        (word.chars().count() <= LONGEST_WORD).then(|| Self::of(key, word, line, column, editor.history().is_typing()))
    }

    fn before(field: &str, head: &str, line: usize, typed: bool, is_word: impl Fn(char) -> bool) -> Option<Self> {
        let word = last_word(head, is_word)?;
        Some(Self::of(field, word, line, head.chars().count(), typed))
    }

    /// `word` that ends before the char `end`.
    fn of(field: &str, word: &str, line: usize, end: usize, typed: bool) -> Self {
        Self {
            field: field.to_owned(),
            word: word.to_owned(),
            line,
            range: end - word.chars().count()..end,
            typed,
        }
    }

    /// Those of `options` that have the letters of the word in their order (as [`fuzzy_match`]), the best first.
    pub fn matching(&self, options: impl IntoIterator<Item = Suggestion>) -> Vec<Suggestion> {
        let mut found: Vec<(i32, Suggestion)> = options
            .into_iter()
            .filter_map(|option| Some((fuzzy_match(&self.word, &option.insert)?.score, option)))
            .collect();
        found.sort_by(|(a, first), (b, second)| {
            b.cmp(a)
                .then_with(|| first.insert.len().cmp(&second.insert.len()))
                .then_with(|| first.insert.cmp(&second.insert))
        });
        found.into_iter().map(|(_, option)| option).collect()
    }

    fn is_at(&self, other: Option<&Self>) -> bool {
        other.is_some_and(|other| other.place() == self.place())
    }

    /// The scroll request that shows the row `marked` of the list: a new one for another row and for another word.
    pub(crate) fn reveal_of(&self, marked: usize) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.place(), marked).hash(&mut hasher);
        hasher.finish()
    }

    fn place(&self) -> (&str, usize, usize, &str) {
        (&self.field, self.line, self.range.start, &self.word)
    }
}

fn last_word(text: &str, is_word: impl Fn(char) -> bool) -> Option<&str> {
    text.rsplit(|char| !is_word(char)).next()
}

/// The words with the letters of the query in their order, in the lines of the editor at most `reach` lines from its own,
/// each once and not the one being typed: what completes names in a text of any language. They come in alphabetical
/// order, for [`CompletionQuery::matching`]. A large document is not read whole for every letter.
pub fn words_around(
    editor: &Editor,
    query: &CompletionQuery,
    reach: usize,
    is_word: impl Fn(char) -> bool,
) -> Vec<Suggestion> {
    let buffer = editor.buffer();
    let last = query.line.saturating_add(reach);
    let caret = buffer.line_start(query.line) + query.range.end;
    let lines = buffer.line_start(query.line.saturating_sub(reach))..buffer.line_end(last);
    let near = caret.saturating_sub(MOST_AROUND / 2)..caret.saturating_add(MOST_AROUND / 2);
    let text = buffer.slice(lines.start.max(near.start)..lines.end.min(near.end));
    let mut found = text.split(|char| !is_word(char) || is_line_break(char));
    // A word the limit cuts is no word of the text.
    if lines.start < near.start {
        found.next();
    }
    if lines.end > near.end {
        found.next_back();
    }
    // This runs for every letter typed: the words are counted where they stand and only the found ones are copied.
    let mut words = HashMap::<&str, usize>::new();
    for word in found {
        if !word.is_empty() && has_letters(&query.word, word) {
            *words.entry(word).or_default() += 1;
        }
    }
    if words.get(query.word.as_str()) == Some(&1) {
        words.remove(query.word.as_str());
    }
    let mut words: Vec<&str> = words.into_keys().collect();
    words.sort_unstable();
    words.into_iter().map(Suggestion::new).collect()
}

/// A suggestion the user took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completed {
    pub query: CompletionQuery,
    pub insert: String,
}

impl Completed {
    /// Puts it into the `text_input` or `text_area` with this key as if the user had typed it over the word: the
    /// application hears the new text the usual way and Ctrl+Z takes it back.
    pub fn into_field<Msg: Send + 'static>(self, key: impl Into<NodeKey>) -> Task<Msg> {
        let Range { start, end } = self.query.range;
        Task::batch([Task::select_text(key, start, end), Task::type_text(self.insert)])
    }

    /// Puts it into the text of a `code_editor`, as one step of its undo.
    pub fn into_editor(self, editor: &mut Editor) {
        let line = self.query.line;
        let Range { start, end } = self.query.range;
        editor.place_caret(Position { line, column: start }, false);
        editor.place_caret(Position { line, column: end }, true);
        editor.insert(&self.insert);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompletionInput {
    /// Up, Down or the pointer over it: the suggestion at this place is marked.
    Mark(CompletionQuery, usize),
    /// Enter, Tab or a press.
    Accept(Completed),
    /// Ctrl+Space: suggestions also for no word at all.
    Ask(CompletionQuery),
    /// Escape: none for this word any more.
    Dismiss(CompletionQuery),
}

/// The list of suggestions of one or more fields, of which one at a time has the focus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompletionState {
    marked: Option<(CompletionQuery, usize)>,
    asked: Option<CompletionQuery>,
    dismissed: Option<CompletionQuery>,
}

impl CompletionState {
    /// The suggestion to put into the text, when one was taken: with [`Completed::into_field`] or
    /// [`Completed::into_editor`].
    pub fn apply(&mut self, input: CompletionInput) -> Option<Completed> {
        match input {
            CompletionInput::Mark(query, index) => self.marked = Some((query, index)),
            CompletionInput::Ask(query) => {
                *self = Self {
                    asked: Some(query),
                    ..Self::default()
                }
            }
            CompletionInput::Dismiss(query) => {
                *self = Self {
                    dismissed: Some(query),
                    ..Self::default()
                }
            }
            CompletionInput::Accept(completed) => {
                // The word it became would only be offered itself again.
                let start = completed.query.range.start;
                *self = Self {
                    dismissed: Some(CompletionQuery {
                        field: completed.query.field.clone(),
                        word: completed.insert.clone(),
                        line: completed.query.line,
                        range: start..start + completed.insert.chars().count(),
                        typed: true,
                    }),
                    ..Self::default()
                };
                return Some(completed);
            }
        }
        None
    }

    /// Whether suggestions are to be shown for the word at all.
    pub(crate) fn wants(&self, query: &CompletionQuery) -> bool {
        let typing = query.typed && !query.word.is_empty();
        !query.is_at(self.dismissed.as_ref()) && (typing || query.is_at(self.asked.as_ref()))
    }

    /// The marked one of `count`: the first until another is marked for this very word.
    pub(crate) fn marked(&self, query: &CompletionQuery, count: usize) -> usize {
        match &self.marked {
            Some((spot, index)) if query.is_at(Some(spot)) => (*index).min(count.saturating_sub(1)),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(head: &str) -> CompletionQuery {
        CompletionQuery::before("note", head, 0, true, is_word_char).unwrap()
    }

    #[test]
    fn the_word_ends_at_the_caret_and_starts_after_what_is_no_letter() {
        assert_eq!((query("let żół").word.as_str(), query("let żół").range), ("żół", 4..7));
        assert_eq!(query("a.b_1").word, "b_1");
        assert_eq!(query("done ").range, 5..5);
        let command = CompletionQuery::before("note", "/he", 0, true, |char| !char.is_whitespace()).unwrap();
        assert_eq!(command.word, "/he");
    }

    #[test]
    fn the_best_match_comes_first() {
        let options = ["reprint", "println", "print", "point"].map(Suggestion::new);
        let found: Vec<String> = query("pri").matching(options).into_iter().map(|s| s.insert).collect();
        assert_eq!(found, ["print", "println", "reprint"]);
    }

    #[test]
    fn an_empty_word_has_to_be_asked_for_and_escape_lasts_for_the_word() {
        let mut state = CompletionState::default();
        assert!(!state.wants(&query("a ")));
        state.apply(CompletionInput::Ask(query("a ")));
        assert!(state.wants(&query("a ")));
        assert!(!state.wants(&query("a b ")), "asked for elsewhere");
        state.apply(CompletionInput::Dismiss(query("pri")));
        assert!(!state.wants(&query("pri")));
        assert!(state.wants(&query("prin")));
        let passed_by = CompletionQuery {
            typed: false,
            ..query("prin")
        };
        assert!(!state.wants(&passed_by));
        state.apply(CompletionInput::Ask(passed_by.clone()));
        assert!(state.wants(&passed_by));
    }

    #[test]
    fn a_mark_belongs_to_its_word_and_what_was_taken_is_not_offered_again() {
        let mut state = CompletionState::default();
        state.apply(CompletionInput::Mark(query("pri"), 2));
        assert_eq!((state.marked(&query("pri"), 5), state.marked(&query("pri"), 2)), (2, 1));
        assert_eq!(state.marked(&query("prin"), 5), 0);
        let completed = Completed {
            query: query("x pri"),
            insert: "print".to_owned(),
        };
        assert_eq!(state.apply(CompletionInput::Accept(completed.clone())), Some(completed));
        assert!(!state.wants(&query("x print")));
        assert!(state.wants(&query("x prints")));
    }

    #[test]
    fn the_words_around_leave_out_the_one_being_typed() {
        let editor = Editor::new("far\nlet pri = print;\npri");
        let words = |head: &str, reach| -> Vec<String> {
            let query = CompletionQuery::before("note", head, 2, true, is_word_char).unwrap();
            let words = words_around(&editor, &query, reach, is_word_char);
            words.into_iter().map(|word| word.insert).collect()
        };
        assert_eq!(words("pri", 1), ["pri", "print"], "it is also a word of its own");
        assert_eq!(words("let", 1), Vec::<String>::new());
        assert_eq!(words("RT", 1), ["print"]);
        assert_eq!(words("pri", 0), Vec::<String>::new());
        assert_eq!(words("", usize::MAX), ["far", "let", "pri", "print"]);
    }

    #[test]
    fn of_a_very_long_line_only_the_words_near_the_caret_count_and_none_is_cut() {
        let mut editor = Editor::new(&("start ".to_owned() + &"abcdefg ".repeat(100_000) + "a"));
        editor.move_caret(zelazo_text_core::Motion::DocumentEnd, false);
        let end = editor.buffer().len_chars();
        let query = CompletionQuery::of("note", "a", 0, end, true);
        let words = words_around(&editor, &query, 9, is_word_char);
        let words: Vec<_> = words.iter().map(|word| word.insert.as_str()).collect();
        assert_eq!(words, ["abcdefg"]);
    }

    #[test]
    fn a_word_ends_with_its_line_even_where_only_spaces_part_words() {
        let editor = Editor::new("/one\r\n/two /three\u{2028}/four\n\n/");
        let query = CompletionQuery::before("note", "/", 4, true, |char| char != ' ').unwrap();
        let words = words_around(&editor, &query, 9, |char| char != ' ');
        let words: Vec<_> = words.iter().map(|word| word.insert.as_str()).collect();
        assert_eq!(words, ["/four", "/one", "/three", "/two"]);
    }

    #[test]
    fn a_code_editor_takes_it_as_one_step() {
        let mut editor = Editor::new("one\nżó pri(x)");
        let query = CompletionQuery::before("note", "żó pri", 1, true, is_word_char).unwrap();
        let insert = "print".to_owned();
        Completed { query, insert }.into_editor(&mut editor);
        assert_eq!(editor.text(), "one\nżó print(x)");
        editor.undo();
        assert_eq!(editor.text(), "one\nżó pri(x)");
    }
}
