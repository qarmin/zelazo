use zelazo_app::{AnyMsg, EventData, Key, Modifiers};
use zelazo_behavior::{Direction, TextField, next_focus};
use zelazo_ir::{Display, EventKind, Layer, Node, NodeKey, Role, Value};
use zelazo_layout::Point;

use crate::{
    HarnessError,
    harness::HarnessCore,
    list_keys::list_role,
    selector::Selector,
    undo::{EditKind, Snapshot},
};

/// What a key press did, so a test can assert on it instead of guessing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyOutcome<Msg> {
    Ignored,
    FocusMoved(NodeKey),
    Message(Msg),
    Edited,
    CaretMoved,
    /// Ctrl+C took the selection of a text field to the clipboard.
    Copied,
}

fn is_text_field(node: &Node) -> bool {
    matches!(node.role, Role::TextInput | Role::TextArea)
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

impl HarnessCore {
    /// Focuses a text field and types `text` into it as if a keyboard did, one change event for the whole string.
    pub fn type_text(&mut self, selector: impl Into<Selector>, text: &str) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        if self.runtime.ui().focus.as_ref() != Some(&key) {
            self.runtime.focus(&key)?;
        }
        self.type_into(&key, text)
    }

    /// Gives a node its value outright, as a screen reader does: a number to a slider, a number box or a spin box
    /// (`Element::on_set_value`), a text to a text field in place of the one it holds.
    pub fn set_value(&mut self, selector: impl Into<Selector>, value: impl Into<Value>) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        self.runtime.sync_view();
        self.dirty = true;
        match value.into() {
            Value::Number(number) => self.dispatch(&key, &EventData::SetValue(number)).map(drop),
            Value::Text(text) => {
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
            self.dirty = true;
            self.dispatch(key, &EventData::Text(text.to_owned()))?;
            return Ok(());
        }
        self.edit_text(key, EditKind::Other, |field| field.insert(text))?;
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
        let Some((Value::Text(value), read_only, max_chars, role)) = self.runtime.node().find(key).and_then(|node| {
            let state = &node.state;
            Some((state.value.clone()?, state.read_only, node.max_chars, node.role))
        }) else {
            return Err(HarnessError::NotATextField(key.clone()));
        };
        let mut field = match self.runtime.ui().text.get(key).copied() {
            Some(cursor) => TextField::with_cursor(value, cursor.caret, cursor.anchor),
            None => TextField::new(value),
        };
        if role == Role::TextArea {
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
        } else if changed {
            let (before, after) = (Snapshot::of(&before), Snapshot::of(&field));
            self.text_history.record(key, before, after, kind);
        }
        self.runtime.ui_mut().set_caret(key, field.caret(), field.anchor());
        self.dirty = true;
        if changed {
            self.runtime.ui_mut().typed_in = Some(key.clone());
            self.dispatch(key, &EventData::Change(Value::Text(field.text().to_owned())))?;
        }
        Ok(changed)
    }

    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        self.held_modifiers = modifiers;
        // The key meets the handlers of the view built for the focus as it is now, not before it moved.
        self.runtime.sync_view();
        self.keep_focus_in_modal(Some(key));
        self.dirty = true;
        let focus = self.runtime.ui().focus.clone();
        if let Some((target, message)) = self.shortcut(key, modifiers)? {
            self.key_presses.press(key, Some(target));
            return Ok(KeyOutcome::Message(message));
        }
        if let Some((target, outcome)) = self.access_key(key, modifiers)? {
            self.key_presses.press(key, Some(target));
            return Ok(outcome);
        }
        if let Some(item) = self.menu_entry(key, modifiers.shift) {
            self.key_presses.press(key, focus);
            self.runtime.focus(&item)?;
            return Ok(KeyOutcome::FocusMoved(item));
        }
        if let Some((target, message)) = self.key_handled_by_focused(key, modifiers)? {
            self.key_presses.press(key, Some(target));
            return Ok(KeyOutcome::Message(message));
        }
        self.key_presses.press(key, focus);
        if let (Key::Char(letter @ ('c' | 'x' | 'v')), true, false) = (key, modifiers.ctrl, modifiers.shift) {
            return self.clipboard_key(letter);
        }
        let outcome = self.unhandled_key(key, modifiers)?;
        if matches!(outcome, KeyOutcome::CaretMoved) {
            self.offer_selection();
        }
        Ok(outcome)
    }

    /// What a key means for the focused node when the application did not take it.
    fn unhandled_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let listed = self.focused_role().and_then(|role| list_role(role, key));
        match key {
            Key::ContextMenu => self.menu_key(),
            Key::F(10) if modifiers.shift => self.menu_key(),
            Key::Tab => self.tab(modifiers.shift),
            Key::Enter | Key::Space => self.activate_focused(key),
            Key::Up | Key::Down if self.focused_role() == Some(Role::TextArea) => {
                self.move_line(key == Key::Down, modifiers)
            }
            _ if let Some(listed) = listed => self.move_in_list(listed),
            Key::Char(letter) if let Some(typed) = self.typed_role(modifiers) => self.type_in_list(letter, typed),
            Key::Up | Key::Down | Key::Escape | Key::Insert | Key::PrintScreen | Key::F(_) => Ok(KeyOutcome::Ignored),
            Key::Left
            | Key::Right
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::Backspace
            | Key::Delete
            | Key::Char(_) => self.edit_key(key, modifiers),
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
        let target = above_modal
            .rev()
            .find(|listener| self.runtime.answers(listener, EventKind::Shortcut, &data));
        match target {
            Some(target) => Ok(Some((target.clone(), self.dispatch(&target, &data)?))),
            None => Ok(None),
        }
    }

    /// A focused node that handles `Key` events owns the keyboard: its message, when the handler wants this key.
    /// A key it does not want goes up to the nearest ancestor that does, except Enter, Space and Tab, which keep
    /// their own meaning for the focused node. With nothing focused, or focus outside the topmost open popup or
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
                let bubbles = !matches!(key, Key::Enter | Key::Space | Key::Tab);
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

    fn tab(&mut self, backwards: bool) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let direction = if backwards {
            Direction::Backward
        } else {
            Direction::Forward
        };
        let target = next_focus(self.runtime.node(), self.runtime.ui().focus.as_ref(), direction);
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
        if !self.runtime.handles(&focus, event) {
            return Ok(KeyOutcome::Ignored);
        }
        Ok(KeyOutcome::Message(self.dispatch(&focus, &data)?))
    }

    fn edit_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some((focus, true)) = self.focused() else {
            return Ok(KeyOutcome::Ignored);
        };
        let (extend, word) = (modifiers.shift, modifiers.ctrl);
        match key {
            Key::Char('z' | 'Z') if word => return self.undo_key(&focus, extend),
            Key::Char('y' | 'Y') if word => return self.undo_key(&focus, true),
            _ => {}
        }
        let kind = match key {
            Key::Char(_) if modifiers.is_command() => return Ok(KeyOutcome::Ignored),
            Key::Char(_) if !word => EditKind::Typing,
            _ => EditKind::Other,
        };
        let changed = self.edit_text(&focus, kind, |field| match key {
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
        Ok(if changed {
            KeyOutcome::Edited
        } else {
            KeyOutcome::CaretMoved
        })
    }

    /// Scrolls a node by a wheel delta, never past its content, and tells the application when it listens.
    pub fn scroll(&mut self, selector: impl Into<Selector>, dx: f32, dy: f32) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        let (x, y) = self.scrolled_by(&key, dx, dy)?;
        self.scroll_to(&key, x, y)
    }

    /// A wheel turned over a window point: the innermost node under it that can still move that way scrolls, so a
    /// list at its end hands the wheel to the page around it. Returns the node that moved. The point is matched
    /// against the last frame, what is on screen: a hovered row or a running transition changes nothing the wheel
    /// cares about, and painting again for each turn of a fast wheel would cost a frame per turn.
    pub fn scroll_at(&mut self, x: f32, y: f32, dx: f32, dy: f32) -> Result<Option<NodeKey>, HarnessError> {
        self.flight = None;
        let moved = self.scroll_chain(Point { x, y }, (dx, dy), false)?;
        if moved.is_some() {
            self.repeat_drag()?;
        }
        Ok(moved)
    }

    /// The innermost box under `point` that can still move by `dx`, `dy` moves; with `panned_only` only a box that
    /// asked to be dragged (`Pan::Scroll`) does.
    pub(crate) fn scroll_chain(
        &mut self,
        point: Point,
        (dx, dy): (f32, f32),
        panned_only: bool,
    ) -> Result<Option<NodeKey>, HarnessError> {
        if self.rendered.is_none() {
            self.ensure_frame()?;
        }
        let Some(layout) = self.hit_layout() else {
            return Ok(None);
        };
        let candidates: Vec<(NodeKey, (f32, f32))> = layout
            .hit_chain(point)
            .iter()
            .map(|placed| (placed, placed.scroll_range()))
            .filter(|(_, range)| range.width > 0.0 || range.height > 0.0)
            .filter(|(placed, _)| !panned_only || crate::pan::scroll_pan(self.runtime.node(), placed).is_some())
            .map(|(placed, range)| (placed.key.clone(), (range.width, range.height)))
            .collect();
        for (key, max) in candidates {
            let current = self.runtime.ui().scroll.get(&key).copied().unwrap_or_default();
            let (new_x, new_y) = self.moved(&key, (dx, dy), max);
            if (new_x - current.x).abs() > f64::EPSILON || (new_y - current.y).abs() > f64::EPSILON {
                self.scroll_to(&key, new_x, new_y)?;
                return Ok(Some(key));
            }
        }
        Ok(None)
    }

    /// The offset of a node after a wheel delta, kept inside its content.
    fn scrolled_by(&mut self, key: &NodeKey, dx: f32, dy: f32) -> Result<(f64, f64), HarnessError> {
        let max = {
            let layout = self.layout()?;
            layout.get(key).map_or((0.0, 0.0), |placed| {
                let range = placed.scroll_range();
                (range.width, range.height)
            })
        };
        Ok(self.moved(key, (dx, dy), max))
    }

    /// Where `key` is scrolled after moving by `dx`, `dy`, kept between 0 and `max`.
    fn moved(&self, key: &NodeKey, (dx, dy): (f32, f32), (max_x, max_y): (f32, f32)) -> (f64, f64) {
        let clamp = |value: f64, max: f32| {
            if value.is_finite() {
                value.clamp(0.0, f64::from(max))
            } else {
                0.0
            }
        };
        let current = self.runtime.ui().scroll.get(key).copied().unwrap_or_default();
        (
            clamp(current.x + f64::from(dx), max_x),
            clamp(current.y + f64::from(dy), max_y),
        )
    }

    pub(crate) fn scroll_to(&mut self, key: &NodeKey, x: f64, y: f64) -> Result<(), HarnessError> {
        let ui = self.runtime.ui_mut();
        ui.scroll.insert(key.clone(), zelazo_app::ScrollOffset { x, y });
        if self.runtime.view_reads_scroll_of(key) {
            self.runtime.refresh();
        }
        self.dirty = true;
        if self.runtime.handles(key, EventKind::Scroll) {
            self.dispatch(key, &EventData::Scroll { x, y })?;
        }
        Ok(())
    }
}

fn no_edit(field: &mut TextField, movement: impl FnOnce(&mut TextField)) -> bool {
    movement(field);
    false
}
