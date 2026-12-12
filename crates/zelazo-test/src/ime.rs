use zelazo_app::Composition;
use zelazo_ir::{NodeKey, Role};
use zelazo_layout::Rect;

use crate::HarnessError;
use crate::harness::HarnessCore;

impl HarnessCore {
    /// The focused node when text can be composed in it: a text field that is not disabled.
    fn composing_in(&self) -> Option<NodeKey> {
        let focus = self.runtime.ui().focus.as_ref()?;
        let node = self.runtime.node().find(focus)?;
        (matches!(node.role, Role::TextInput | Role::TextArea) && !node.state.disabled).then(|| focus.clone())
    }

    /// Whether an input method has something to type into; a window switches it on and off with this.
    pub fn wants_ime(&self) -> bool {
        self.composing_in().is_some()
    }

    /// The input method shows `text` as being composed in the focused text field, with its own cursor at the byte
    /// offsets `(start, end)` of that text, as winit reports it: a caret where they are equal, else the active segment
    /// (at the end when `None`). An empty text ends the composition without typing.
    pub fn ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) -> Result<(), HarnessError> {
        self.dirty = true;
        if text.is_empty() {
            self.runtime.ui_mut().composition = None;
            return Ok(());
        }
        self.keep_focus_in_modal(None);
        let Some(key) = self.composing_in() else {
            return Err(HarnessError::NoSuchNode(
                "a focused text field to compose in".to_owned(),
            ));
        };
        let cursor = cursor
            .filter(|&(start, end)| start <= end && text.is_char_boundary(start) && text.is_char_boundary(end))
            .map_or(text.len()..text.len(), |(start, end)| start..end);
        self.runtime.ui_mut().composition = Some(Composition {
            key,
            text: text.to_owned(),
            cursor,
        });
        Ok(())
    }

    /// The input method is done: `text` is typed into the focused text field and the composition ends. An empty text
    /// only ends it, as an empty preedit does: platforms differ in which of the two they send.
    pub fn ime_commit(&mut self, text: &str) -> Result<(), HarnessError> {
        if text.is_empty() {
            return self.ime_preedit("", None);
        }
        self.dirty = true;
        self.runtime.ui_mut().composition = None;
        self.keep_focus_in_modal(None);
        let Some(key) = self.composing_in() else {
            return Err(HarnessError::NoSuchNode(
                "a focused text field to compose in".to_owned(),
            ));
        };
        self.type_text(key, text)
    }

    /// A press on `target` inside the field being composed in commits the composition first, as browsers do, so the
    /// press moves the caret in a value that holds the composed text.
    pub(crate) fn commit_composition_on_press(&mut self, target: Option<&NodeKey>) -> Result<(), HarnessError> {
        let Some(composition) = &self.runtime.ui().composition else {
            return Ok(());
        };
        let inside = target.is_some_and(|target| {
            self.runtime
                .node()
                .find(&composition.key)
                .is_some_and(|field| field.find(target).is_some())
        });
        if !inside || self.composing_in().as_ref() != Some(&composition.key) {
            return Ok(());
        }
        let text = composition.text.clone();
        self.ime_commit(&text)
    }

    /// Where the caret of the focused text field is in the window, in units of layout: an input method puts its
    /// candidate list next to it. The field itself when it draws no caret, `None` when no text field has focus.
    pub fn ime_area(&mut self) -> Result<Option<Rect>, HarnessError> {
        let Some(key) = self.composing_in() else {
            return Ok(None);
        };
        let mut caret = None;
        if let Some(field) = self.runtime.node().find(&key) {
            field.visit_indexed(|node, _| {
                if node.role == Role::Caret {
                    caret = Some(node.key.clone());
                }
            });
        }
        match caret {
            Some(caret) => self.rect(caret).map(Some),
            None => self.rect(key).map(Some),
        }
    }
}
