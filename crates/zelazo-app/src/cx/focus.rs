//! What a view asks about the keyboard focus, and which changes of it and of the carets it is built again for.

use std::sync::{MutexGuard, PoisonError, atomic::Ordering};

use rustc_hash::FxHashSet;
use zelazo_ir::{InputMode, NodeKey};

use super::{Focused, ViewCx};
use crate::UiStore;

/// What a view asked of the focus and the carets.
#[derive(Default)]
pub(super) struct FocusRead {
    /// It asked which node has the focus, whichever that is.
    whole: bool,
    /// The nodes asked for their focus, caret, selection or composition. Hashed: every text field asks for its own in
    /// every build, and a page has a thousand of them.
    nodes: FxHashSet<NodeKey>,
}

impl ViewCx {
    /// The node that has the keyboard focus, and whether typed text goes into it (an editable text field, or a node
    /// with `on_text`): what an on-screen keyboard looks at to know when to show itself. In [`ViewCx::scoped`] only a node
    /// of that subtree counts, so a keyboard for the whole window is built outside of it. A view that asks is built
    /// again whenever the focus moves; for one node ask [`ViewCx::is_focused`].
    pub fn focused(&self) -> Option<Focused<'_>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.focus_read().whole = true;
        let key = self.name_here(self.focus.as_ref()?)?;
        Some(Focused {
            key,
            takes_text: self.focus_field.is_some(),
            input_mode: self.focus_field.map_or_else(InputMode::default, |field| field.mode),
            capital: self.focus_field.is_some_and(|field| field.capital),
        })
    }

    /// Whether the node with this key has the keyboard focus. A view that asks is built again when that node gets or
    /// loses it.
    pub fn is_focused(&self, key: &str) -> bool {
        self.asks_focus_of(key);
        self.focus.as_ref().is_some_and(|focus| self.is_key_of(focus, key))
    }

    /// Whether the node with this key has the keyboard focus with its ring showing (the keyboard moved it there, not
    /// a click): what shows to someone who cannot hover what a pointer would.
    pub fn shows_focus_on(&self, key: &str) -> bool {
        self.is_focused(key) && self.focus_visible
    }

    /// Notes that the view depends on the focus, the caret and the composition of this node.
    pub(super) fn asks_focus_of(&self, key: &str) -> NodeKey {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        self.focus_read().nodes.insert(key.clone());
        key
    }

    pub(super) fn focus_read(&self) -> MutexGuard<'_, FocusRead> {
        self.focus_read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the view asked which node has the focus.
    pub(crate) fn reads_focus(&self) -> bool {
        self.focus_read().whole
    }

    /// The node whose focus, caret or composition in `ui` gives the view another answer than it was built from.
    pub(super) fn stale_focus(&self, ui: &UiStore) -> Option<NodeKey> {
        let read = self.focus_read();
        // Whoever asks which node has the focus sees of its field too whether a capital comes next, which its caret says.
        let asked = |key: &&NodeKey| {
            let focused = || ui.focus.as_ref() == Some(*key) || self.focus.as_ref() == Some(*key);
            read.nodes.contains(*key) || (read.whole && focused())
        };
        let changed = |was: Option<&NodeKey>, is: Option<&NodeKey>| {
            let nodes = is.into_iter().chain(was).filter(|_| was != is);
            nodes.into_iter().find(asked).cloned()
        };
        let ring = || {
            let focus = ui.focus.as_ref().filter(|_| self.focus_visible != ui.focus_visible);
            focus.filter(|key| read.nodes.contains(*key)).cloned()
        };
        let composed = || {
            let composed = ui.composition.iter().chain(&self.composition);
            let mut nodes = composed
                .filter(|_| self.composition != ui.composition)
                .map(|composition| &composition.key);
            nodes.find(asked).cloned()
        };
        let dropped = || {
            let fields = ui.text_drop.iter().chain(&self.text_drop).map(|(field, _)| field);
            fields.filter(|_| self.text_drop != ui.text_drop).find(asked).cloned()
        };
        let caret = || {
            if *self.text == ui.text {
                return None;
            }
            let mut moved = ui
                .text
                .keys()
                .chain(self.text.keys())
                .filter(|key| self.text.get(*key) != ui.text.get(*key));
            moved.find(asked).cloned()
        };
        changed(self.focus.as_ref(), ui.focus.as_ref())
            .or_else(ring)
            .or_else(|| changed(self.menu_opener.as_ref(), ui.menu_opener()))
            .or_else(|| changed(self.typed_in.as_ref(), ui.typed_in.as_ref()))
            .or_else(|| changed(self.selected_all.as_ref(), ui.selected_all.as_ref()))
            .or_else(composed)
            .or_else(dropped)
            .or_else(caret)
    }
}
