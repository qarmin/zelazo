//! What a view asks about text: the focused node, carets, compositions and where the carets of a text fall.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use zelazo_ir::{InputMode, NodeKey, Token};

use super::{Focused, TextMetrics, ViewCx};
use crate::ui::TextCursor;

impl ViewCx {
    /// The node that has the keyboard focus, and whether typed text goes into it (an editable text field, or a node
    /// with `on_text`): what an on-screen keyboard looks at to know when to show itself.
    pub fn focused(&self) -> Option<Focused<'_>> {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.focus.as_ref().map(|key| Focused {
            key: key.as_str(),
            takes_text: self.focus_field.is_some(),
            input_mode: self.focus_field.map_or_else(InputMode::default, |field| field.mode),
            capital: self.focus_field.is_some_and(|field| field.capital),
        })
    }

    /// Whether the node with this key has the keyboard focus with its ring showing (the keyboard moved it there, not
    /// a click): what shows a tooltip to someone who cannot hover.
    pub fn shows_focus_on(&self, key: &str) -> bool {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.focus_visible && self.focus.as_ref().is_some_and(|focus| focus.as_str() == key)
    }

    /// How far up the content holding the focused node has to move so that the node clears the on-screen keyboard
    /// (a node in `Layer::Keyboard`) by a small margin, as Android's `adjustPan` moves the window; 0 without a
    /// keyboard or a focused node. `Element::pans_for_keyboard` applies it to a node.
    pub fn keyboard_pan(&self) -> f32 {
        self.pan_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.keyboard_pan
    }

    /// The caret and selection anchor of the text field with this key while it has focus: what it needs to draw
    /// them. A field that was never edited has its caret at offset 0.
    pub fn caret(&self, key: &str) -> Option<TextCursor> {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = NodeKey::new(key);
        (self.focus.as_ref() == Some(&key)).then(|| self.text.get(&key).copied().unwrap_or_default())
    }

    /// What an input method is composing in the text field with this key, and the byte offset of its cursor in
    /// that text. The field shows it at the caret; it is not in the value until the input method commits it.
    pub fn composition(&self, key: &str) -> Option<(&str, usize)> {
        self.focus_read.store(true, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        let composition = self.composition.as_ref()?;
        (composition.key.as_str() == key && self.focus.as_ref() == Some(&composition.key))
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
        Some(metrics.caret_offsets(text, &typography))
    }

    /// Where a caret stands in `text` wrapped at `width` as a text node of that width paints it: `chars + 1`
    /// places `(x, line)`. `None` without a text engine or with no such typography token.
    pub fn wrapped_carets(&self, text: &str, typography: &str, width: f32) -> Option<Arc<[(f32, u32)]>> {
        let metrics = self.text_metrics.as_ref()?;
        let typography = self.theme.typography(&Token::from(typography)).ok()?;
        metrics.wrapped_carets(text, &typography, width)
    }
}
