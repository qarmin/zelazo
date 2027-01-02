use std::ops::Range;

use zelazo_app::Composition;
use zelazo_ir::{Capitalize, InputMode, NodeKey, Role, Value};
use zelazo_layout::Rect;

use crate::{HarnessError, cause::Reason, harness::HarnessCore, undo::EditKind};

/// The text field an input method types into, as it needs to see it (byte offsets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImeField {
    /// The value with the text being composed put in at the caret (in place of the selection).
    pub text: String,
    pub selection: Range<usize>,
    pub composing: Option<Range<usize>>,
    pub multiline: bool,
    pub mode: InputMode,
    pub capitalize: Capitalize,
    /// The focused field: a keyboard starts over when this changes.
    pub field: NodeKey,
}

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
        self.dirty.add(Reason::Keyboard);
        if text.is_empty() {
            self.runtime.ui_mut().composition = None;
            return Ok(());
        }
        self.keep_focus_in_modal(None);
        self.ime_finish_left()?;
        let Some(key) = self.composing_in() else {
            return Err(HarnessError::NoSuchNode(
                "a focused text field to compose in".to_owned(),
            ));
        };
        let cursor = cursor
            .filter(|&(start, end)| start <= end && text.is_char_boundary(start) && text.is_char_boundary(end))
            .map_or(text.len()..text.len(), |(start, end)| start..end);
        self.show_caret(&key);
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
        self.dirty.add(Reason::Keyboard);
        if let Some(composition) = self.runtime.ui_mut().composition.take()
            && self.runtime.ui().focus.as_ref() != Some(&composition.key)
            && self.runtime.node().find(&composition.key).is_some()
        {
            return self.type_into(&composition.key, text);
        }
        self.keep_focus_in_modal(None);
        let Some(key) = self.composing_in() else {
            return Err(HarnessError::NoSuchNode(
                "a focused text field to compose in".to_owned(),
            ));
        };
        self.type_text(key, text)
    }

    /// What is being composed becomes part of the text of its field, as browsers and Qt do when the field or the window
    /// loses the keyboard. Does nothing when nothing is composed.
    pub fn ime_finish(&mut self) -> Result<(), HarnessError> {
        let Some(composition) = self.runtime.ui_mut().composition.take() else {
            return Ok(());
        };
        self.dirty.add(Reason::Keyboard);
        let node = self.runtime.node().find(&composition.key);
        if node.is_some_and(|node| !node.state.disabled) {
            self.type_into(&composition.key, &composition.text)?;
        }
        Ok(())
    }

    /// Finishes the composition before `key` gets the focus, so that the field it is in hears its text before it hears
    /// that the focus left it.
    pub(crate) fn ime_finish_before(&mut self, key: &NodeKey) -> Result<(), HarnessError> {
        if self
            .runtime
            .ui()
            .composition
            .as_ref()
            .is_some_and(|composition| composition.key != *key)
        {
            self.ime_finish()?;
        }
        Ok(())
    }

    /// Whether the application took the focus from the field that is composed in.
    pub fn ime_was_left(&self) -> bool {
        let ui = self.runtime.ui();
        (ui.composition.as_ref()).is_some_and(|composition| ui.focus.as_ref() != Some(&composition.key))
    }

    pub(crate) fn ime_finish_left(&mut self) -> Result<(), HarnessError> {
        if self.ime_was_left() { self.ime_finish() } else { Ok(()) }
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

    /// The focused text field with its selection and what an input method composes in it, for a soft keyboard that
    /// keeps its own copy of the text (Android's `InputConnection`). `None` when no text field has the focus.
    pub fn ime_field(&self) -> Option<ImeField> {
        let key = self.composing_in()?;
        let node = self.runtime.node().find(&key)?;
        let Some(Value::Text(value)) = node.state.value.clone() else {
            return None;
        };
        let multiline = node.role == Role::TextArea;
        let (mode, capitalize) = (node.input_mode, node.capitalize);
        let cursor = self.runtime.ui().text.get(&key).copied().unwrap_or_default();
        let (start, end) = (cursor.caret.min(cursor.anchor), cursor.caret.max(cursor.anchor));
        let (start, end) = (start.min(value.len()), end.min(value.len()));
        let (head, tail) = (value.get(..start)?, value.get(end..)?);
        match self
            .runtime
            .ui()
            .composition
            .as_ref()
            .filter(|composition| composition.key == key)
        {
            Some(composition) => {
                let mut text = String::with_capacity(value.len() + composition.text.len());
                text.push_str(head);
                text.push_str(&composition.text);
                text.push_str(tail);
                Some(ImeField {
                    text,
                    selection: start + composition.cursor.start..start + composition.cursor.end,
                    composing: Some(start..start + composition.text.len()),
                    multiline,
                    mode,
                    capitalize,
                    field: key,
                })
            }
            None => Some(ImeField {
                text: value,
                selection: start..end,
                composing: None,
                multiline,
                mode,
                capitalize,
                field: key,
            }),
        }
    }

    /// The input method moved the selection of the field (byte offsets of its text without a composition: any
    /// composition is committed first, which leaves the text as the method saw it).
    pub fn ime_select(&mut self, start: usize, end: usize) -> Result<(), HarnessError> {
        self.ime_finish()?;
        let Some(key) = self.composing_in() else {
            return Ok(());
        };
        let length = self.ime_field().map_or(0, |field| field.text.len());
        self.runtime
            .ui_mut()
            .set_caret(&key, end.min(length), start.min(length));
        self.dirty.add(Reason::Keyboard);
        Ok(())
    }

    /// The input method wants the text in `start..end` composed again (a word it edits after a backspace): the text
    /// leaves the field and becomes the composition, so what the method types next replaces it.
    pub fn ime_recompose(&mut self, start: usize, end: usize) -> Result<(), HarnessError> {
        self.ime_finish()?;
        let Some(key) = self.composing_in() else {
            return Ok(());
        };
        let Some(field) = self.ime_field() else {
            return Ok(());
        };
        let (start, end) = (start.min(end), start.max(end));
        let Some(word) = field
            .text
            .get(start..end)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
        else {
            return Ok(());
        };
        self.runtime.ui_mut().set_caret(&key, end, start);
        self.edit_text(&key, EditKind::Other, |field| field.insert(""))?;
        self.runtime.ui_mut().composition = Some(Composition {
            key,
            cursor: word.len()..word.len(),
            text: word,
        });
        self.dirty.add(Reason::Keyboard);
        Ok(())
    }
}
