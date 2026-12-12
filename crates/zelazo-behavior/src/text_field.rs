use std::borrow::Cow;
use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Text an input method is composing but has not committed yet (the underlined text while typing Japanese or Chinese).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    /// Selected part of the composition in byte offsets of `text`, if the input method reports one.
    pub cursor: Option<Range<usize>>,
}

/// Editing logic of a single line of text: caret, selection, deletion and movement by grapheme and word.
/// It is a plain value with no widget attached, built from the application's text and the caret kept in the UI store,
/// so the same code serves every text input, built-in or custom. All offsets are bytes and always on grapheme boundaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    text: String,
    caret: usize,
    anchor: usize,
    max_graphemes: Option<usize>,
    preedit: Option<Preedit>,
    multiline: bool,
}

impl TextField {
    /// A field with the caret at the end.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let end = text.len();
        Self {
            text,
            caret: end,
            anchor: end,
            max_graphemes: None,
            preedit: None,
            multiline: false,
        }
    }

    /// A field with a stored caret and selection anchor; offsets that fall inside a character or beyond the end are moved
    /// back to the nearest boundary, because the text may have changed since the cursor was stored.
    pub fn with_cursor(text: impl Into<String>, caret: usize, anchor: usize) -> Self {
        let text = text.into();
        let (caret, anchor) = (snap_back(&text, caret), snap_back(&text, anchor));
        Self {
            text,
            caret,
            anchor,
            max_graphemes: None,
            preedit: None,
            multiline: false,
        }
    }

    /// A field of several lines (a text area): inserted line breaks stay, `\r\n` and `\r` become `\n`.
    #[must_use]
    pub fn multiline(mut self) -> Self {
        self.multiline = true;
        self
    }

    #[must_use]
    pub fn with_max_graphemes(mut self, limit: usize) -> Self {
        self.max_graphemes = Some(limit);
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn selected_text(&self) -> &str {
        self.text.get(self.selection()).unwrap_or("")
    }

    /// Inserts text at the caret, replacing the selection. Line breaks are dropped unless the field is
    /// [`multiline`](Self::multiline), and the grapheme limit is respected. Returns whether the text changed.
    pub fn insert(&mut self, input: &str) -> bool {
        let cleaned: String = if self.multiline {
            input.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            input.chars().filter(|c| !matches!(c, '\n' | '\r')).collect()
        };
        let allowed = self.allowed_graphemes();
        let accepted: String = cleaned.graphemes(true).take(allowed).collect();
        if accepted.is_empty() && !self.has_selection() {
            return false;
        }
        self.replace_selection(&accepted);
        true
    }

    pub fn backspace(&mut self) -> bool {
        if self.has_selection() {
            return self.delete_selection();
        }
        let start = prev_boundary(&self.text, self.caret);
        self.delete_range(start..self.caret)
    }

    pub fn delete(&mut self) -> bool {
        if self.has_selection() {
            return self.delete_selection();
        }
        let end = next_boundary(&self.text, self.caret);
        self.delete_range(self.caret..end)
    }

    pub fn delete_word_backward(&mut self) -> bool {
        if self.has_selection() {
            return self.delete_selection();
        }
        let start = word_left(&self.text, self.caret);
        self.delete_range(start..self.caret)
    }

    pub fn delete_word_forward(&mut self) -> bool {
        if self.has_selection() {
            return self.delete_selection();
        }
        let end = word_right(&self.text, self.caret);
        self.delete_range(self.caret..end)
    }

    /// Without `extend`, a selection collapses to its left edge instead of moving, as in every text field.
    pub fn move_left(&mut self, extend: bool) {
        let target = if self.has_selection() && !extend {
            self.selection().start
        } else {
            prev_boundary(&self.text, self.caret)
        };
        self.move_to(target, extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        let target = if self.has_selection() && !extend {
            self.selection().end
        } else {
            next_boundary(&self.text, self.caret)
        };
        self.move_to(target, extend);
    }

    pub fn move_word_left(&mut self, extend: bool) {
        self.move_to(word_left(&self.text, self.caret), extend);
    }

    pub fn move_word_right(&mut self, extend: bool) {
        self.move_to(word_right(&self.text, self.caret), extend);
    }

    pub fn move_home(&mut self, extend: bool) {
        self.move_to(0, extend);
    }

    pub fn move_end(&mut self, extend: bool) {
        self.move_to(self.text.len(), extend);
    }

    /// Puts the caret at a byte offset, as a click does; with `extend` the anchor stays (shift click).
    pub fn set_caret(&mut self, offset: usize, extend: bool) {
        self.move_to(snap_back(&self.text, offset), extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    pub fn set_preedit(&mut self, preedit: Option<Preedit>) {
        self.preedit = preedit;
    }

    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }

    /// Turns the composition into real text; returns whether the text changed.
    pub fn commit_preedit(&mut self) -> bool {
        match self.preedit.take() {
            Some(preedit) => self.insert(&preedit.text),
            None => false,
        }
    }

    /// The text as it is drawn: the composition shown in place at the caret, not yet part of `text`.
    pub fn display_text(&self) -> Cow<'_, str> {
        match (&self.preedit, self.text.get(..self.caret), self.text.get(self.caret..)) {
            (Some(preedit), Some(head), Some(tail)) if !preedit.text.is_empty() => {
                Cow::Owned(format!("{head}{}{tail}", preedit.text))
            }
            _ => Cow::Borrowed(&self.text),
        }
    }

    fn allowed_graphemes(&self) -> usize {
        let Some(limit) = self.max_graphemes else {
            return usize::MAX;
        };
        let kept = self.text.graphemes(true).count()
            - self
                .text
                .get(self.selection())
                .map_or(0, |selected| selected.graphemes(true).count());
        limit.saturating_sub(kept)
    }

    fn move_to(&mut self, target: usize, extend: bool) {
        self.caret = target;
        if !extend {
            self.anchor = target;
        }
    }

    fn delete_selection(&mut self) -> bool {
        self.replace_selection("");
        true
    }

    fn delete_range(&mut self, range: Range<usize>) -> bool {
        if range.is_empty() {
            return false;
        }
        self.text.replace_range(range.clone(), "");
        self.move_to(range.start, false);
        true
    }

    fn replace_selection(&mut self, replacement: &str) {
        let selection = self.selection();
        self.text.replace_range(selection.clone(), replacement);
        self.move_to(selection.start + replacement.len(), false);
    }
}

/// Largest valid char boundary at or before `index`.
fn snap_back(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn prev_boundary(text: &str, index: usize) -> usize {
    text.get(..index)
        .and_then(|head| head.grapheme_indices(true).next_back())
        .map_or(0, |(start, _)| start)
}

fn next_boundary(text: &str, index: usize) -> usize {
    text.get(index..)
        .and_then(|tail| tail.graphemes(true).next())
        .map_or(text.len(), |grapheme| index + grapheme.len())
}

fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

fn word_left(text: &str, index: usize) -> usize {
    text.split_word_bound_indices()
        .rev()
        .find(|(start, segment)| *start < index && is_word(segment))
        .map_or(0, |(start, _)| start)
}

fn word_right(text: &str, index: usize) -> usize {
    text.split_word_bound_indices()
        .find(|(start, segment)| start + segment.len() > index && is_word(segment))
        .map_or(text.len(), |(start, segment)| start + segment.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str, caret: usize, anchor: usize) -> TextField {
        TextField::with_cursor(text, caret, anchor)
    }

    #[test]
    fn typing_inserts_at_the_caret_and_moves_it_past_the_text() {
        let mut f = field("ac", 1, 1);
        assert!(f.insert("b"));
        assert_eq!((f.text(), f.caret(), f.anchor()), ("abc", 2, 2));
        assert!(f.insert("żó"));
        assert_eq!((f.text(), f.caret()), ("abżóc", 6));
        assert!(!f.insert(""), "nothing typed, nothing changed");
    }

    #[test]
    fn typing_over_a_selection_replaces_it() {
        let mut f = field("hello world", 5, 0);
        assert_eq!(f.selected_text(), "hello");
        f.insert("bye");
        assert_eq!((f.text(), f.caret()), ("bye world", 3));
        assert!(!f.has_selection());
    }

    #[test]
    fn line_breaks_are_dropped_in_a_single_line_field() {
        let mut f = TextField::new("");
        f.insert("a\nb\r\nc");
        assert_eq!(f.text(), "abc");
        assert!(!f.insert("\n"), "only a line break typed: no change");
    }

    #[test]
    fn backspace_and_delete_remove_whole_grapheme_clusters() {
        let family = "👨\u{200d}👩\u{200d}👧";
        let mut f = TextField::new(format!("a{family}e\u{301}"));
        assert!(f.backspace());
        assert_eq!(
            f.text(),
            format!("a{family}"),
            "e with its combining accent is one unit"
        );
        assert!(f.backspace());
        assert_eq!(f.text(), "a", "the family emoji is one unit");
        assert!(f.backspace() && !f.backspace(), "nothing left to remove");
        let mut g = field(&format!("{family}b"), 0, 0);
        assert!(g.delete());
        assert_eq!(g.text(), "b");
        assert!(!field("x", 1, 1).delete(), "nothing after the caret");
    }

    #[test]
    fn deleting_a_selection_ignores_the_direction() {
        for edit in [
            TextField::backspace as fn(&mut TextField) -> bool,
            TextField::delete,
            TextField::delete_word_backward,
            TextField::delete_word_forward,
        ] {
            let mut f = field("one two three", 7, 3);
            assert!(edit(&mut f));
            assert_eq!(f.text(), "one three");
            assert_eq!((f.caret(), f.anchor()), (3, 3));
        }
    }

    #[test]
    fn arrows_move_by_character_and_collapse_a_selection_to_its_edge() {
        let mut f = field("zażółć", 0, 0);
        f.move_right(false);
        f.move_right(false);
        assert_eq!(f.caret(), 2);
        f.move_right(false);
        assert_eq!(f.caret(), 4, "ż takes two bytes");
        f.move_left(true);
        assert_eq!((f.caret(), f.anchor(), f.selected_text()), (2, 4, "ż"));
        f.move_left(false);
        assert_eq!(
            (f.caret(), f.anchor()),
            (2, 2),
            "collapses to the left edge, it does not move one more"
        );
        let mut g = field("abcd", 1, 3);
        g.move_right(false);
        assert_eq!((g.caret(), g.anchor()), (3, 3), "collapses to the right edge");
    }

    #[test]
    fn home_end_select_all_and_clicks() {
        let mut f = field("hello", 2, 2);
        f.move_end(true);
        assert_eq!(f.selected_text(), "llo");
        f.move_home(false);
        assert_eq!((f.caret(), f.anchor()), (0, 0));
        f.select_all();
        assert_eq!(f.selected_text(), "hello");
        f.set_caret(3, false);
        assert_eq!((f.caret(), f.anchor()), (3, 3));
        f.set_caret(1, true);
        assert_eq!((f.caret(), f.anchor()), (1, 3), "shift click keeps the anchor");
        f.set_caret(999, false);
        assert_eq!(f.caret(), 5, "a click past the end lands at the end");
    }

    #[test]
    fn word_movement_and_word_deletion_skip_punctuation_and_spaces() {
        let text = "hello, świat  again";
        let mut f = field(text, 0, 0);
        f.move_word_right(false);
        assert_eq!(f.caret(), 5);
        f.move_word_right(false);
        assert_eq!(text.get(f.caret()..), Some("  again"), "to the end of świat");
        f.move_word_left(false);
        assert_eq!(text.get(f.caret()..), Some("świat  again"));
        f.move_word_left(false);
        assert_eq!(f.caret(), 0);
        let mut g = field(text, text.len(), text.len());
        assert!(g.delete_word_backward());
        assert_eq!(g.text(), "hello, świat  ");
        let mut h = field(text, 0, 0);
        assert!(h.delete_word_forward());
        assert_eq!(h.text(), ", świat  again");
    }

    #[test]
    fn a_stored_cursor_inside_a_character_or_past_the_end_is_repaired() {
        let f = field("żółw", 1, 100);
        assert_eq!(
            (f.caret(), f.anchor()),
            (0, 7),
            "caret inside ż snaps back, an anchor past the end snaps to the end"
        );
        assert!(f.text().is_char_boundary(f.caret()) && f.text().is_char_boundary(f.anchor()));
    }

    #[test]
    fn the_grapheme_limit_counts_clusters_and_leaves_room_for_the_replaced_selection() {
        let mut f = TextField::new("ab").with_max_graphemes(4);
        assert!(f.insert("cdef"));
        assert_eq!(f.text(), "abcd");
        assert!(!f.insert("x"), "full");
        f.set_caret(1, false);
        f.set_caret(3, true);
        assert!(f.insert("XYZ"));
        assert_eq!(
            f.text(),
            "aXYd",
            "the two replaced characters made room, but only for two more"
        );
    }

    #[test]
    fn a_composition_is_shown_in_place_and_commits_into_the_text() {
        let mut f = field("ab", 1, 1);
        f.set_preedit(Some(Preedit {
            text: "にほん".into(),
            cursor: Some(0..3),
        }));
        assert_eq!(f.display_text(), "aにほんb");
        assert_eq!(f.text(), "ab", "the real text is untouched while composing");
        assert!(f.commit_preedit());
        assert_eq!((f.text(), f.caret(), f.preedit().is_none()), ("aにほんb", 10, true));
        assert!(!f.commit_preedit());
        f.set_preedit(Some(Preedit::default()));
        assert_eq!(f.display_text(), "aにほんb", "an empty composition shows nothing extra");
    }

    #[test]
    fn the_caret_always_stays_on_a_character_boundary() {
        let text = "a日本e\u{301}👨\u{200d}👩ż";
        for start in 0..=text.len() {
            let mut f = field(text, start, start);
            for step in 0..text.len() + 2 {
                match step % 6 {
                    0 => f.move_right(false),
                    1 => f.move_word_right(step % 2 == 0),
                    2 => f.move_left(true),
                    3 => f.move_word_left(false),
                    4 => {
                        f.backspace();
                    }
                    _ => {
                        f.delete();
                    }
                }
                assert!(
                    f.text().is_char_boundary(f.caret()) && f.text().is_char_boundary(f.anchor()),
                    "{start} {step} {:?} {} {}",
                    f.text(),
                    f.caret(),
                    f.anchor()
                );
            }
        }
    }
}
