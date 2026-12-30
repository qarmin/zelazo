//! What a view asks about text: the focused node, carets, compositions and where the carets of a text fall.

use std::{
    ops::Range,
    sync::{Arc, atomic::Ordering},
};

use zelazo_ir::{InputMode, NodeKey, TextAlign, TextSpan, Token, WritingDirection, has_right_to_left};

use super::{Focused, TextMetrics, ViewCx};
use crate::ui::TextCursor;

impl ViewCx {
    /// The node that has the keyboard focus, and whether typed text goes into it (an editable text field, or a node
    /// with `on_text`): what an on-screen keyboard looks at to know when to show itself. In [`ViewCx::scoped`] only a node
    /// of that subtree counts, so a keyboard for the whole window is built outside of it.
    pub fn focused(&self) -> Option<Focused<'_>> {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.name_here(self.focus.as_ref()?)?;
        Some(Focused {
            key,
            takes_text: self.focus_field.is_some(),
            input_mode: self.focus_field.map_or_else(InputMode::default, |field| field.mode),
            capital: self.focus_field.is_some_and(|field| field.capital),
        })
    }

    /// Whether the node with this key has the keyboard focus with its ring showing (the keyboard moved it there, not
    /// a click): what shows to someone who cannot hover what a pointer would.
    pub fn shows_focus_on(&self, key: &str) -> bool {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.focus_visible && self.focus.as_ref().is_some_and(|focus| self.is_key_of(focus, key))
    }

    /// How far up the content holding the focused node has to move so that the node clears the on-screen keyboard
    /// (a node in `Layer::Keyboard`) by a small margin, as Android's `adjustPan` moves the window; 0 without a
    /// keyboard or a focused node. `Element::pans_for_keyboard` applies it to a node.
    pub fn keyboard_pan(&self) -> f32 {
        self.pan_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.keyboard_pan
    }

    /// The caret and selection anchor of the text field with this key while it has focus, or while an open menu
    /// has it instead (what the menu acts on stays in sight): what it needs to draw them. A field that was never
    /// edited has its caret after its text.
    pub fn caret(&self, key: &str) -> Option<TextCursor> {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        let holds = |holder: &Option<NodeKey>| holder.as_ref() == Some(&key);
        (holds(&self.focus) || holds(&self.menu_opener)).then(|| self.text.get(&key).copied().unwrap_or_default())
    }

    /// Whether the caret of the text field with this key stands where typing or deleting left it, not where a key or
    /// the pointer put it: when a list of suggestions may come by itself.
    pub fn is_typing_in(&self, key: &str) -> bool {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.typed_in.as_ref().is_some_and(|typed| self.is_key_of(typed, key))
    }

    /// The selected part of the text field with this key, as a byte range of its value, whether or not it has the
    /// focus; `None` when nothing is selected. What a menu of the field or a counter of selected characters reads.
    pub fn selection(&self, key: &str) -> Option<Range<usize>> {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        let cursor = self.text.get(&self.key(key))?;
        let range = cursor.caret.min(cursor.anchor)..cursor.caret.max(cursor.anchor);
        (!range.is_empty()).then_some(range)
    }

    /// What an input method is composing in the text field with this key, and the byte offset of its cursor in
    /// that text. The field shows it at the caret; it is not in the value until the input method commits it.
    pub fn composition(&self, key: &str) -> Option<(&str, usize)> {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        let composition = self.composition.as_ref()?;
        (self.is_key_of(&composition.key, key) && self.focus.as_ref() == Some(&composition.key))
            .then_some((composition.text.as_str(), composition.cursor.start))
    }

    /// The bytes of the composed text the input method works on now (a clause being converted), `None` when its
    /// cursor is a caret: drawn with a thicker underline than the rest.
    pub fn composition_segment(&self, key: &str) -> Option<Range<usize>> {
        let composition = self.composition.as_ref()?;
        self.composition(key)?;
        Some(composition.cursor.clone()).filter(|cursor| !cursor.is_empty())
    }

    pub(crate) fn set_text_metrics(&mut self, metrics: Arc<dyn TextMetrics>) {
        self.forget_memos();
        self.text_metrics = Some(metrics);
    }

    /// Caret offsets of a one-line text in the typography of a theme token such as `type.mono` (see
    /// [`TextMetrics`]). `None` when the runtime has no text engine (a bare `Runtime` in a unit test) or the theme
    /// has no such token; a widget then falls back to an estimate.
    pub fn caret_offsets(&self, text: &str, typography: &str) -> Option<Arc<[f32]>> {
        let metrics = self.text_metrics.as_ref()?;
        let typography = self.theme.typography(&Token::from(typography)).ok()?;
        Some(metrics.caret_offsets(text, &typography, self.direction))
    }

    /// How wide `text` is on one line. `None` as for `caret_offsets`.
    pub fn text_width(&self, text: &str, typography: &str) -> Option<f32> {
        // Where the text turns, its right end may be the edge of a letter in its middle, which no caret stands at.
        let all = 0..text.chars().count();
        if let Some(parts) = self.selected_spans(text, typography, &all, None) {
            return Some(parts.iter().map(|part| part.2).fold(0.0, f32::max));
        }
        let offsets = self.caret_offsets(text, typography)?;
        Some(offsets.iter().copied().fold(0.0, f32::max))
    }

    /// The parts of its lines the `chars` of a text with right-to-left letters, or in an area that runs so, cover, each `(line, left, right)`: what
    /// lies side by side there need not be neighbours in the text, so the offsets of its two ends do not tell what is
    /// selected. `wrapped` is the width and the alignment for a text of several lines. `None` for a text that runs only
    /// from the left, where the offsets do, and as for `caret_offsets`.
    pub fn selected_spans(
        &self,
        text: &str,
        typography: &str,
        chars: &Range<usize>,
        wrapped: Option<(f32, TextAlign)>,
    ) -> Option<Vec<(u32, f32, f32)>> {
        if self.direction == WritingDirection::Ltr && !has_right_to_left(text) {
            return None;
        }
        let metrics = self.text_metrics.as_ref()?;
        let typography = self.theme.typography(&Token::from(typography)).ok()?;
        metrics.selected_spans(text, &typography, chars, wrapped, self.direction)
    }

    /// Where a caret stands in `text` wrapped at `width` as a text node of that width and alignment with
    /// `TextOverflow::BreakWords` paints it: `chars + 1` places `(x, line)`. `None` without a text engine or with no such typography token.
    pub fn wrapped_carets(
        &self,
        text: &str,
        typography: &str,
        width: f32,
        align: TextAlign,
    ) -> Option<Arc<[(f32, u32)]>> {
        let metrics = self.text_metrics.as_ref()?;
        let typography = self.theme.typography(&Token::from(typography)).ok()?;
        metrics.wrapped_carets(text, &typography, width, align, self.direction)
    }

    /// Where `parts` of a text stand that a text node `width` wide paints with these `spans` and
    /// `TextOverflow::BreakWords`: for each piece of a line a part covers, which part it is and its left, top, right and
    /// bottom edge. What lies over a link in a text or a word to point at is placed by it. `None` as for
    /// `caret_offsets`.
    pub fn part_boxes(
        &self,
        text: &str,
        (typography, spans): (&str, &[TextSpan]),
        parts: &[Range<usize>],
        (width, align): (f32, TextAlign),
    ) -> Option<Vec<(usize, [f32; 4])>> {
        let metrics = self.text_metrics.as_ref()?;
        let mut typography = self.theme.typography(&Token::from(typography)).ok()?;
        self.theme.set_parts(&mut typography, spans, drop);
        let byte = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        let parts: Vec<Range<u32>> = parts.iter().map(|part| byte(part.start)..byte(part.end)).collect();
        metrics.part_boxes(text, &typography, &parts, (width, align, self.direction))
    }
}
