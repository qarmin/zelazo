//! What a press does to the keyboard focus and to the caret of the field it lands on, for a finger once it is known
//! whether it was a tap or a hold.

use zelazo_app::EventData;
use zelazo_behavior::{entry_point, is_focusable};
use zelazo_ir::{EventKind, FocusPlace, NodeKey};
use zelazo_layout::Point;

use crate::{HarnessError, harness::HarnessCore};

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
                    self.dirty = true;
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
        } else if !self.runtime.node().find(key).is_some_and(|node| node.keeps_focus) {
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
        if let Some(point) = late.point
            && !self.handles(&late.key, EventKind::PointerDown)
            && self.hold_on_text(&late.key, point)?
        {
            self.runtime.focus_by_pointer(&late.key)?;
            return Ok(());
        }
        self.apply_late_focus(late)
    }

    /// The node a click on `key` or its access key focuses: its forwarding target, or itself, when focusable.
    pub(crate) fn focused_by(&self, key: &NodeKey) -> Option<NodeKey> {
        let root = self.runtime.node();
        let node = root.find(key)?;
        let Some(target) = &node.forward_focus else {
            return is_focusable(node).then(|| node.key.clone());
        };
        entry_point(root.find(target)?)
    }
}
