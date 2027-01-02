//! An input method composing text in the focused field, and where it shows its candidates.

use zelazo_app::App;
use zelazo_layout::Rect;

use super::Session;

impl<A: App> Session<A> {
    /// An input method shows `text` as being composed in the focused text field, its cursor at the byte offsets
    /// `cursor` (a caret or the active segment); an empty text ends the composition.
    pub fn ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        if !text.is_empty() {
            self.text_typed();
        }
        let result = self.harness_mut().ime_preedit(text, cursor);
        self.settle(result);
    }

    /// The input method types `text` into the focused text field.
    pub fn ime_commit(&mut self, text: &str) {
        self.text_typed();
        let result = self.harness_mut().ime_commit(text);
        self.settle(result);
    }

    /// The input method is taken away: what it was composing becomes part of its field.
    pub fn ime_finish(&mut self) {
        let result = self.harness_mut().ime_finish();
        self.settle(result);
    }

    /// Finishes a composition whose field the application took the focus from. Asked before every frame, so without one
    /// it is no input: that would start the blinking of the caret again.
    pub(crate) fn ime_finish_left(&mut self) {
        if self.harness().ime_was_left() {
            self.ime_finish();
        }
    }

    /// The input method moved the selection to these byte offsets of the field's text (a composition is committed first).
    pub fn ime_select(&mut self, start: usize, end: usize) {
        let result = self.harness_mut().ime_select(start, end);
        self.settle(result);
    }

    /// The input method wants the text between these byte offsets composed again.
    pub fn ime_recompose(&mut self, start: usize, end: usize) {
        let result = self.harness_mut().ime_recompose(start, end);
        self.settle(result);
    }

    /// Where an input method should put its candidates, in pixels of the window: the caret of the focused text
    /// field. `None` when no text field has focus, and the window then needs no input method.
    pub fn ime_area(&mut self) -> Option<Rect> {
        let scale = self.harness().scale_factor();
        let area = self.harness_mut().ime_area().ok().flatten()?;
        Some(Rect::new(
            area.x * scale,
            area.y * scale,
            area.width * scale,
            area.height * scale,
        ))
    }
}
