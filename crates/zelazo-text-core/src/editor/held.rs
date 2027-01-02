//! Selected text taken by the pointer to another place.

use std::ops::Range;

use super::Editor;
use crate::{
    buffer::Position,
    history::Kind,
    selection::{Selection, Selections},
};

/// A press on the selected text, which stays selected until the release.
#[derive(Clone, Debug)]
pub(super) struct Held {
    pressed: usize,
    /// Where the pointer took the text so far, once it left the place it was pressed at.
    to: Option<usize>,
}

impl Editor {
    /// The pointer was pressed on the selected text: a drag takes the text along instead of selecting. With several
    /// selections, or none, the press puts the caret there.
    pub fn hold_selected(&mut self, position: Position) {
        if self.selections.len() != 1 || self.selections.primary().is_caret() {
            return self.place_caret(position, false);
        }
        let pressed = self.buffer.index(position);
        self.held = Some((self.revision, self.selections.clone(), Held { pressed, to: None }));
    }

    fn held(&self) -> Option<&Held> {
        let (revision, selections, held) = self.held.as_ref()?;
        (*revision == self.revision && *selections == self.selections).then_some(held)
    }

    /// Whether the press on the selected text goes on.
    pub fn holds_selected(&self) -> bool {
        self.held().is_some()
    }

    /// Whether the held text left the place it was pressed at.
    pub fn moves_selected(&self) -> bool {
        self.held().is_some_and(|held| held.to.is_some())
    }

    /// The pointer moved to `position`; whether it holds the selected text.
    pub(super) fn take_held(&mut self, position: Position) -> bool {
        if !self.holds_selected() {
            return false;
        }
        let at = self.buffer.index(position);
        if let Some((_, _, held)) = &mut self.held
            && (held.to.is_some() || at != held.pressed)
        {
            held.to = Some(at);
        }
        true
    }

    /// Where the held text would go; none inside of itself.
    pub fn drop_place(&self) -> Option<Position> {
        let at = self.held()?.to?;
        let own = self.selections.primary().range();
        (at <= own.start || own.end <= at).then(|| self.buffer.position(at))
    }

    /// The button went up: the held text goes to [`Editor::drop_place`], or a copy of it, as one undo step, and stays
    /// selected. A press that stayed puts the caret where it was.
    pub fn drop_held(&mut self, copies: bool) {
        let place = self.drop_place().map(|position| self.buffer.index(position));
        let Some(held) = self.held().cloned() else {
            self.held = None;
            return;
        };
        self.held = None;
        if held.to.is_none() {
            self.set_selections(Selections::single(Selection::caret(held.pressed)));
        } else if let Some(at) = place {
            self.move_selected(at, copies);
        }
    }

    /// The text stays where it is and selected.
    pub fn let_go_of_held(&mut self) {
        self.held = None;
    }

    fn move_selected(&mut self, at: usize, copies: bool) {
        let own: Range<usize> = self.selections.primary().range();
        if !copies && (at == own.start || at == own.end) {
            return;
        }
        let text = self.buffer.slice(own.clone());
        let start = if copies || at <= own.start { at } else { at - own.len() };
        let after = Selections::single(Selection::new(start, start + own.len()));
        let put = (at..at, text);
        let changes = if copies {
            vec![put]
        } else if at < own.start {
            vec![put, (own, String::new())]
        } else {
            vec![(own, String::new()), put]
        };
        self.apply_changes(Kind::Other, &changes, after);
        self.history.seal();
    }
}
