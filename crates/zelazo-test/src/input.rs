use zelazo_app::{AnyMsg, EventData, Key, Modifiers};
use zelazo_behavior::{Direction, TextField, next_focus};
use zelazo_ir::{Code, Diagnostic, Display, EventKind, Layer, Node, NodeKey, Role, Value};

use crate::{
    HarnessError,
    cause::Reason,
    clipboard::ClipboardKey,
    harness::HarnessCore,
    list_keys::list_role,
    primary::is_secret,
    render::Rendered,
    reveal::{Reveal, next_step},
    selector::Selector,
    turning::Turned,
    undo::EditKind,
};

/// What a key press did, so a test can assert on it instead of guessing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyOutcome<Msg> {
    Ignored,
    FocusMoved(NodeKey),
    Message(Msg),
    Edited,
    CaretMoved,
    /// Nothing wanted the key and this node scrolled by it.
    Scrolled(NodeKey),
    /// Ctrl+C took the selection of a text field to the clipboard.
    Copied,
}

pub(crate) fn is_text_field(node: &Node) -> bool {
    node.role.holds_caret()
}

/// The keys from `key` up to the root, nearest first; empty when `key` is not in the tree.
pub(crate) fn ancestors_and_self(root: &Node, key: &NodeKey) -> Vec<NodeKey> {
    fn walk(node: &Node, key: &NodeKey, path: &mut Vec<NodeKey>) -> bool {
        path.push(node.key.clone());
        if node.key == *key || node.children.iter().any(|child| walk(child, key, path)) {
            return true;
        }
        path.pop();
        false
    }
    let mut path = Vec::new();
    walk(root, key, &mut path);
    path.reverse();
    path
}

/// Bytes. The whole text of a plain field is laid out, which takes about a hundred times as much memory for one line.
const MOST_IN_A_FIELD: usize = 16 * 1024 * 1024;

impl HarnessCore {
    /// Focuses a text field and types `text` into it as if a keyboard did, one change event for the whole string.
    pub fn type_text(&mut self, selector: impl Into<Selector>, text: &str) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        if self.runtime.ui().focus.as_ref() != Some(&key) {
            self.ime_finish_before(&key)?;
            self.runtime.focus(&key)?;
        }
        self.type_into(&key, text)
    }

    /// Gives a node its value outright, as a screen reader does: a number to a slider, a number box or a spin box
    /// (`Element::on_set_value`), a text to a text field in place of the one it holds.
    pub fn set_value(&mut self, selector: impl Into<Selector>, value: impl Into<Value>) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        self.runtime.sync_view();
        self.dirty.add(Reason::Keyboard);
        match value.into() {
            Value::Number(number) => self.dispatch(&key, &EventData::SetValue(number)).map(drop),
            Value::Text(text) => {
                self.ime_finish_before(&key)?;
                self.runtime.focus(&key)?;
                self.edit_text(&key, EditKind::Other, |field| {
                    field.select_all();
                    field.insert(&text)
                })
                .map(drop)
            }
            _ => Err(HarnessError::NotATextField(key)),
        }
    }

    /// Text for a node as a keyboard gives it: an event for a node with `on_text`, an edit at the caret of a field.
    pub(crate) fn type_into(&mut self, key: &NodeKey, text: &str) -> Result<(), HarnessError> {
        if self.runtime.handles(key, EventKind::Text) {
            self.dirty.add(Reason::Keyboard);
            self.show_caret(key);
            self.dispatch(key, &EventData::Text(text.to_owned()))?;
            return Ok(());
        }
        // An input method and an on-screen keyboard give letters one by one too.
        let one_letter = text.chars().nth(1).is_none();
        let kind = if one_letter { EditKind::Typing } else { EditKind::Other };
        self.edit_text(key, kind, |field| field.insert(text))?;
        Ok(())
    }

    /// Builds a `TextField` from the application's text and the caret in the UI store, lets `change` edit it, stores the
    /// caret again and sends the new text to the application when it changed. Returns whether the text changed.
    pub(crate) fn edit_text(
        &mut self,
        key: &NodeKey,
        kind: EditKind,
        change: impl FnOnce(&mut TextField) -> bool,
    ) -> Result<bool, HarnessError> {
        let Some((Value::Text(value), read_only, secret, max_chars, role)) =
            self.runtime.node().find(key).and_then(|node| {
                let state = &node.state;
                Some((
                    state.value.clone()?,
                    state.read_only,
                    is_secret(node),
                    node.max_chars,
                    node.role,
                ))
            })
        else {
            return Err(HarnessError::NotATextField(key.clone()));
        };
        let mut field = match self.runtime.ui().text.get(key).copied() {
            Some(cursor) => TextField::with_cursor(value, cursor.caret, cursor.anchor),
            None => TextField::new(value),
        };
        if matches!(role, Role::TextArea | Role::SelectableText) {
            field = field.multiline();
        }
        if let Some(max) = max_chars {
            field = field.with_max_graphemes(max.get() as usize);
        }
        let before = field.clone();
        let mut changed = change(&mut field);
        if read_only && changed {
            // Moving the caret and selecting are fine in a read-only field; a change to the text is undone.
            field = before;
            changed = false;
        } else if changed && field.text().len() > MOST_IN_A_FIELD.max(before.text().len()) {
            field = before;
            changed = false;
            let message = format!("a text put in {key} would make it longer than {MOST_IN_A_FIELD} bytes");
            self.runtime.report(
                Diagnostic::new(Code::FieldTooLong, message)
                    .hint("the field is as it was; a code_editor takes texts of any length"),
            );
        } else if changed && !secret {
            self.text_history.record(key, &before, &field, kind);
        }
        self.runtime.ui_mut().set_caret(key, field.caret(), field.anchor());
        self.show_caret(key);
        self.dirty.add(Reason::Keyboard);
        if changed {
            self.runtime.ui_mut().typed_in = Some(key.clone());
            self.dispatch(key, &EventData::Change(Value::Text(field.text().to_owned())))?;
        }
        Ok(changed)
    }

    pub(crate) fn press_read_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
    ) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        self.close_hints(Reason::Keyboard);
        if let Some(taken_back) = self.key_takes_drag_back(key) {
            return Ok(taken_back);
        }
        // The key meets the handlers of the view built for the focus as it is now, not before it moved.
        self.runtime.sync_view();
        self.keep_focus_in_modal(Some(key));
        self.dirty.add(Reason::Keyboard);
        let focus = self.runtime.ui().focus.clone();
        if let Some((target, message)) = self.shortcut(key, modifiers)? {
            self.key_presses.press(key, Some(target));
            return Ok(KeyOutcome::Message(message));
        }
        if let Some((target, outcome)) = self.access_key(key, modifiers)? {
            self.key_presses.press(key, Some(target));
            return Ok(outcome);
        }
        if let Some(item) = self.key_from_pointed(key)? {
            self.key_presses.press(key, focus);
            return Ok(KeyOutcome::FocusMoved(item));
        }
        if let Some(item) = self.menu_entry(key, modifiers.shift) {
            self.key_presses.press(key, focus);
            self.runtime.focus(&item)?;
            return Ok(KeyOutcome::FocusMoved(item));
        }
        let selects_all = modifiers.ctrl && key == Key::Char('a');
        if let Some(focus) = focus.as_ref().filter(|_| !selects_all) {
            self.watch_caret(focus);
        }
        if let Some((target, message)) = self.key_handled_by_focused(key, modifiers)? {
            if focus.as_ref() == Some(&target) && self.is_on_title() {
                // Its column may have gone out of sight: it was moved, or its edge was.
                self.runtime.ui_mut().focus_moves += 1;
            }
            self.key_presses.press(key, Some(target));
            return Ok(KeyOutcome::Message(message));
        }
        self.key_presses.press(key, focus);
        if let Some(action) = ClipboardKey::of(key, modifiers) {
            return self.clipboard_key(action);
        }
        let outcome = match self.unhandled_key(key, modifiers)? {
            KeyOutcome::Ignored => self.scroll_by_key(key, modifiers)?,
            outcome => outcome,
        };
        if matches!(outcome, KeyOutcome::CaretMoved) {
            self.offer_selection();
        }
        Ok(outcome)
    }

    /// What a key means for the focused node when the application did not take it.
    fn unhandled_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let on_title = self.is_on_title();
        let listed = (self
            .focused_role()
            .filter(|_| !on_title || self.title_takes(key, modifiers)))
        .and_then(|role| list_role(role, key));
        match key {
            Key::ContextMenu => self.menu_key(),
            Key::F(10) if modifiers.shift => self.menu_key(),
            Key::Tab => self.tab(modifiers.shift),
            Key::Enter | Key::Space => self.activate_focused(key),
            _ if let Some(step) = self.area_step(key, modifiers) => self.move_in_area(step, modifiers.shift),
            _ if let Some(listed) = listed => self.move_in_list(listed),
            Key::Down if self.title_takes(key, modifiers) => match self.table_under_title() {
                Some(table) => {
                    self.runtime.focus(&table)?;
                    Ok(KeyOutcome::FocusMoved(table))
                }
                None => Ok(KeyOutcome::Ignored),
            },
            Key::Char(letter) if let Some(typed) = self.typed_role(modifiers) => self.type_in_list(letter, typed),
            Key::Up
            | Key::Down
            | Key::PageUp
            | Key::PageDown
            | Key::Escape
            | Key::Insert
            | Key::PrintScreen
            | Key::Alt
            | Key::F(_) => Ok(KeyOutcome::Ignored),
            Key::Backspace | Key::Delete if modifiers.ctrl && modifiers.shift => {
                self.delete_to_edge(key == Key::Delete)
            }
            Key::Left | Key::Right | Key::Home | Key::End | Key::Backspace | Key::Delete => {
                self.edit_key(key, modifiers)
            }
            Key::Char(letter) => match self.edit_key(key, modifiers)? {
                KeyOutcome::Ignored if self.stray_letter(letter, modifiers)?.is_some() => Ok(KeyOutcome::Edited),
                outcome => Ok(outcome),
            },
        }
    }

    /// A node that listens for shortcuts hears the key before anything else; the last such node in the tree that
    /// wants it gets it. An open modal layer hides the shortcuts of the nodes under it, as Slint stops keys at a
    /// popup: those before it in the tree, its ancestors among them.
    fn shortcut(&mut self, key: Key, modifiers: Modifiers) -> Result<Option<(NodeKey, AnyMsg)>, HarnessError> {
        let data = EventData::Shortcut { key, modifiers };
        let mut listeners = Vec::new();
        let (mut order, mut modal) = (0, 0);
        self.runtime.node().visit_indexed(|node, _| {
            if node.layer == Layer::Modal && node.layout.display != Display::Hidden {
                modal = order;
            }
            if node.listens.contains(EventKind::Shortcut) && !node.state.disabled {
                listeners.push((order, node.key.clone()));
            }
            order += 1;
        });
        let above_modal = listeners.into_iter().filter(|&(at, _)| at >= modal).map(|(_, key)| key);
        // The focused node itself first: a field that records keys gets them whatever stands after it.
        let focus = self.runtime.ui().focus.as_ref();
        let (own, others): (Vec<_>, Vec<_>) = above_modal.partition(|key| Some(key) == focus);
        let target = own
            .into_iter()
            .chain(others.into_iter().rev())
            .find(|listener| self.runtime.answers(listener, EventKind::Shortcut, &data));
        match target {
            Some(target) => Ok(Some((target.clone(), self.dispatch(&target, &data)?))),
            None => Ok(None),
        }
    }

    /// A focused node that handles `Key` events owns the keyboard: its message, when the handler wants this key.
    /// A key it does not want goes up to the nearest ancestor that does, except Enter, Space and Tab
    /// (without Ctrl or Alt), which keep their own meaning for the focused node, and the keys a text field edits with. With nothing focused, or focus outside the topmost open popup or
    /// dialog, that one gets the key. Escape closes an open menu before the focused node or a dialog around it hears it.
    fn key_handled_by_focused(
        &mut self,
        key: Key,
        modifiers: Modifiers,
    ) -> Result<Option<(NodeKey, AnyMsg)>, HarnessError> {
        let data = EventData::Key { key, modifiers };
        if key == Key::Escape
            && let Some(menu) = self.open_menu().filter(|menu| self.wants_key(menu, &data))
        {
            return Ok(Some((menu.clone(), self.dispatch(&menu, &data)?)));
        }
        let layer = self.top_layer_with_keys();
        let target = match self.runtime.ui().focus.clone() {
            Some(focus) => {
                let chord = modifiers.ctrl || modifiers.is_command();
                let own = matches!(key, Key::Enter | Key::Space | Key::Tab) && !chord;
                let bubbles = !own && !self.field_takes(key, modifiers) && !self.title_takes(key, modifiers);
                let chain = ancestors_and_self(self.runtime.node(), &focus);
                let handler = chain
                    .iter()
                    .take(if bubbles { chain.len() } else { 1 })
                    .find(|key| self.wants_key(key, &data))
                    .cloned();
                let inside_layer = layer.as_ref().is_some_and(|(top, _)| chain.contains(top));
                match (handler, layer) {
                    (Some(handler), _) => handler,
                    (None, Some((_, layer))) if !inside_layer && self.wants_key(&layer, &data) => layer,
                    _ => return Ok(None),
                }
            }
            None => match layer {
                Some((_, layer)) if self.wants_key(&layer, &data) => layer,
                _ => return Ok(None),
            },
        };
        Ok(Some((target.clone(), self.dispatch(&target, &data)?)))
    }

    fn wants_key(&self, key: &NodeKey, data: &EventData) -> bool {
        self.runtime.answers(key, EventKind::Key, data)
    }

    /// The last popup or modal subtree in tree order (a list opened inside a dialog comes after the dialog), and its
    /// first node that handles keys.
    fn top_layer_with_keys(&self) -> Option<(NodeKey, NodeKey)> {
        let mut top: Option<&Node> = None;
        self.runtime.node().visit_indexed(|node, _| {
            if matches!(node.layer, Layer::Popup | Layer::Modal) {
                top = Some(node);
            }
        });
        let top = top?;
        let mut handler = None;
        top.visit_indexed(|node, _| {
            if handler.is_none() && node.listens.contains(EventKind::Key) {
                handler = Some(node.key.clone());
            }
        });
        Some((top.key.clone(), handler?))
    }

    pub fn key(&mut self, key: Key) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        self.press_key(key, Modifiers::NONE)
    }

    fn focus_waits_to_be_shown(&self) -> bool {
        let step = |rendered: &Rendered| {
            let (root, ui) = (self.runtime.node(), self.runtime.ui());
            next_step(root, &rendered.layout, ui, self.memory.revealed)
        };
        matches!(self.rendered.as_ref().map(step), Some(Reveal::Scroll(..)))
    }

    fn tab(&mut self, backwards: bool) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let direction = if backwards {
            Direction::Backward
        } else {
            Direction::Forward
        };
        // Only a scroll to the place the last Tab went to builds what comes after it.
        if self.focus_waits_to_be_shown() {
            self.ensure_frame()?;
            self.dirty.add(Reason::Keyboard);
        }
        self.ime_finish()?;
        let place = self.runtime.ui().focus_place();
        let target = next_focus(self.runtime.node(), place.as_ref(), direction);
        match target {
            Some(target) => {
                self.runtime.focus(&target)?;
                self.select_line_field(&target);
                Ok(KeyOutcome::FocusMoved(target))
            }
            None => Ok(KeyOutcome::Ignored),
        }
    }

    /// Tab into a field of one line selects its text, so typing replaces it, as in Qt, Slint, GTK and browsers; a text
    /// area keeps its caret, because typing over a whole page of text is no use.
    pub(crate) fn select_line_field(&mut self, key: &NodeKey) {
        let length = match self.runtime.node().find(key) {
            Some(node) if node.role == Role::TextInput => match &node.state.value {
                Some(Value::Text(text)) => text.len(),
                _ => return,
            },
            _ => return,
        };
        self.runtime.ui_mut().set_caret(key, length, 0);
    }

    pub(crate) fn focused_role(&self) -> Option<Role> {
        let focus = self.runtime.ui().focus.as_ref()?;
        self.runtime.node().find(focus).map(|node| node.role)
    }

    pub(crate) fn focused(&self) -> Option<(NodeKey, bool)> {
        let key = self.runtime.ui().focus.clone()?;
        let text_field = self
            .runtime
            .node()
            .find(&key)
            .is_some_and(|node| is_text_field(node) && node.state.value.is_some());
        Some((key, text_field))
    }

    pub(crate) fn activate_focused(&mut self, key: Key) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, text_field)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        if text_field && key == Key::Space {
            return self.edit_key(Key::Char(' '), Modifiers::NONE);
        }
        if key == Key::Enter && self.focused_role() == Some(Role::TextArea) {
            return self.edit_key(Key::Char('\n'), Modifiers::NONE);
        }
        let (event, data) = if text_field {
            let text = match self
                .runtime
                .node()
                .find(&focus)
                .and_then(|node| node.state.value.clone())
            {
                Some(Value::Text(text)) => text,
                _ => String::new(),
            };
            (EventKind::Submit, EventData::Submit(text))
        } else {
            (EventKind::Press, EventData::Press)
        };
        if self.runtime.handles(&focus, event) {
            return Ok(KeyOutcome::Message(self.dispatch(&focus, &data)?));
        }
        match self.enter_button(&focus).filter(|_| key == Key::Enter) {
            Some(button) => Ok(KeyOutcome::Message(self.dispatch(&button, &EventData::Press)?)),
            None => Ok(KeyOutcome::Ignored),
        }
    }

    fn edit_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, true)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        // Without a caret in sight the arrows belong to the page.
        let moves = matches!(key, Key::Left | Key::Right | Key::Home | Key::End);
        if moves && !modifiers.shift && self.focused_role() == Some(Role::SelectableText) {
            return Ok(KeyOutcome::Ignored);
        }
        self.column = None;
        let (extend, word) = (modifiers.shift, modifiers.ctrl);
        match key {
            Key::Char('z' | 'Z') if word => return self.undo_key(&focus, extend),
            Key::Char('y' | 'Y') if word => return self.undo_key(&focus, true),
            _ => {}
        }
        let kind = match key {
            Key::Char(_) if modifiers.is_command() => return Ok(KeyOutcome::Ignored),
            Key::Char(_) if !word => EditKind::Typing,
            Key::Backspace if !word => EditKind::Backspace,
            Key::Delete if !word => EditKind::Delete,
            _ => EditKind::Other,
        };
        let (key, turned) = match self.step_in_turning(&focus, key, modifiers)? {
            Turned::Caret(at) => (key, Some(at)),
            Turned::Key(key) => (key, None),
        };
        let changed = self.edit_text(&focus, kind, |field| match key {
            Key::Left | Key::Right if let Some(at) = turned => no_edit(field, |f| f.set_caret(at, extend)),
            Key::Left if word => no_edit(field, |f| f.move_word_left(extend)),
            Key::Left => no_edit(field, |f| f.move_left(extend)),
            Key::Right if word => no_edit(field, |f| f.move_word_right(extend)),
            Key::Right => no_edit(field, |f| f.move_right(extend)),
            Key::Home => no_edit(field, |f| f.move_home(extend)),
            Key::End => no_edit(field, |f| f.move_end(extend)),
            Key::Backspace if word => field.delete_word_backward(),
            Key::Backspace => field.backspace(),
            Key::Delete if word => field.delete_word_forward(),
            Key::Delete => field.delete(),
            Key::Char('a') if word => no_edit(field, TextField::select_all),
            Key::Char(character) if !word => field.insert(&character.to_string()),
            _ => false,
        })?;
        if word && key == Key::Char('a') {
            self.runtime.ui_mut().selected_all = Some(focus);
        }
        Ok(if changed {
            KeyOutcome::Edited
        } else {
            KeyOutcome::CaretMoved
        })
    }
}

fn no_edit(field: &mut TextField, movement: impl FnOnce(&mut TextField)) -> bool {
    movement(field);
    false
}
