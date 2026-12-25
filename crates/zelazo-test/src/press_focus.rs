//! What a press does to the keyboard focus and to the caret of the field it lands on, for a finger once it is known
//! whether it was a tap or a hold.

use zelazo_app::{EventData, PointerPress};
use zelazo_behavior::{entry_point, is_focusable};
use zelazo_ir::{EventKind, FocusPlace, Focusing, NodeKey, Role};
use zelazo_layout::{Point, Rect};

use crate::{HarnessError, cause::Reason, harness::HarnessCore, late_down::LateDown};

/// A press of a finger whose caret and focus wait for the lift (`Harness::late_focus`).
#[derive(Clone, Debug)]
pub(crate) struct LateFocus {
    pub key: NodeKey,
    pub point: Option<Point>,
    pub extend: bool,
    pub clicks: u8,
    /// The hold's own take of the focus and the word has been done; the lift of the finger leaves them be.
    pub done: bool,
}

impl HarnessCore {
    /// What the press of a finger that turned out to be a tap does to a text field and to the focus.
    pub(crate) fn apply_late_focus(&mut self, late: &LateFocus) -> Result<(), HarnessError> {
        if let Some(point) = late.point
            && !self.handles(&late.key, EventKind::PointerDown)
        {
            let stood = self.collapsed_caret(&late.key);
            if self.place_text_caret(&late.key, point, late.extend, late.clicks)? {
                self.runtime.focus_by_pointer(&late.key)?;
                // The menu of Android's insertion point: a second tap on the caret, or a double tap on a word.
                let again = stood.is_some() && stood == self.collapsed_caret(&late.key);
                if (again || late.clicks >= 2) && self.handles(&late.key, EventKind::TextMenu) {
                    self.dispatch(&late.key, &EventData::TextMenu)?;
                    self.dirty.add(Reason::Pointer);
                }
                return Ok(());
            }
        }
        self.focus_pressed(&late.key)
    }

    /// A press takes the focus to what it lands on; a node that cannot hold it takes it from the field that has it,
    /// as clicking the page does in a browser (the soft keyboard goes with it, and Tab goes on from there), unless the node `keeps_focus`.
    pub(crate) fn focus_pressed(&mut self, key: &NodeKey) -> Result<(), HarnessError> {
        if let Some(target) = self.focused_by(key) {
            self.runtime.focus_by_pointer(&target)?;
        } else if !self
            .runtime
            .node()
            .find(key)
            .is_some_and(|node| node.focusing == Focusing::Kept)
        {
            match self.covering_modal() {
                Some(modal) => self.runtime.lend_focus(&modal),
                None => self.runtime.blur(),
            }
            self.runtime.ui_mut().lost_focus = Some(FocusPlace::At(key.clone()));
        }
        Ok(())
    }

    /// Where the caret of the focused field `key` stands when nothing is selected.
    fn collapsed_caret(&self, key: &NodeKey) -> Option<usize> {
        (self.runtime.ui().focus.as_ref() == Some(key))
            .then(|| self.runtime.ui().text.get(key).copied())
            .flatten()
            .filter(|cursor| cursor.caret == cursor.anchor)
            .map(|cursor| cursor.caret)
    }

    /// What the press of a finger that turned out to be a hold does to a text field: it takes the focus and the word
    /// under it, and keeps a selection it was held on.
    pub(crate) fn apply_hold_focus(&mut self, late: &LateFocus) -> Result<(), HarnessError> {
        if self.is_editor(&late.key) {
            self.focus_pressed(&late.key)?;
            if let Some(LateDown {
                key,
                down: EventData::PointerDown(press),
                ..
            }) = self.late_down.take()
            {
                let long_press = true;
                self.tell(&key, &EventData::PointerDown(PointerPress { long_press, ..press }))?;
            }
            return Ok(());
        }
        if let Some(point) = late.point
            && !self.handles(&late.key, EventKind::PointerDown)
            && self.hold_on_text(&late.key, point)?
        {
            self.runtime.focus_by_pointer(&late.key)?;
            return Ok(());
        }
        self.apply_late_focus(late)
    }

    /// A text field that takes its presses itself, as `code_editor` does.
    pub(crate) fn is_editor(&self, key: &NodeKey) -> bool {
        let is_text = |node: &zelazo_ir::Node| matches!(node.role, Role::TextInput | Role::TextArea);
        self.handles(key, EventKind::PointerDown) && self.runtime.node().find(key).is_some_and(is_text)
    }

    /// Where the caret of the focused editor `key` is drawn, when a finger can ask for its menu.
    pub(crate) fn editor_caret(&self, key: &NodeKey) -> Option<Rect> {
        if self.runtime.ui().focus.as_ref() != Some(key)
            || !self.handles(key, EventKind::TextMenu)
            || !self.is_editor(key)
        {
            return None;
        }
        let caret = NodeKey::joined(key.as_str(), "-caret");
        self.hit_layout()?.get(&caret).map(|placed| placed.rect)
    }

    /// A finger lifted from an editor after a tap: it asks for the menu by the rules of `apply_late_focus`, the caret
    /// being the one the editor draws and `stood` where it was before.
    pub(crate) fn ask_editor_menu(&mut self, late: &LateFocus, stood: Option<Rect>) -> Result<(), HarnessError> {
        if !self.is_editor(&late.key) || !self.handles(&late.key, EventKind::TextMenu) || self.runtime.hold_started() {
            return Ok(());
        }
        let again = stood.is_some() && {
            self.ensure_frame()?;
            stood == self.editor_caret(&late.key)
        };
        if again || late.clicks >= 2 {
            self.dispatch(&late.key, &EventData::TextMenu)?;
            self.dirty.add(Reason::Pointer);
        }
        Ok(())
    }

    /// The node a click on `key` or its access key focuses: its forwarding target, or itself, when focusable.
    pub(crate) fn focused_by(&self, key: &NodeKey) -> Option<NodeKey> {
        let root = self.runtime.node();
        let node = root.find(key)?;
        let Some(target) = node.forward_focus() else {
            return is_focusable(node).then(|| node.key.clone());
        };
        entry_point(root.find(target)?)
    }
}
