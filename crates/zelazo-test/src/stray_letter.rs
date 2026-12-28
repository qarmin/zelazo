//! A letter typed where nothing takes it goes to the field that asks for such letters (`Element::focused_by_typing`).

use zelazo_app::Modifiers;
use zelazo_behavior::is_focusable;
use zelazo_ir::{Display, Focusing, Layer, Node, NodeKey};

use crate::{HarnessError, harness::HarnessCore, input::is_text_field};

impl HarnessCore {
    /// Gives the focus to that field and the letter after its text. Returns the field, if there is one.
    pub(crate) fn stray_letter(&mut self, letter: char, modifiers: Modifiers) -> Result<Option<NodeKey>, HarnessError> {
        if modifiers.ctrl || modifiers.is_command() || letter.is_control() || self.open_menu().is_some() {
            return Ok(None);
        }
        let Some(field) = self.field_for_letters() else {
            return Ok(None);
        };
        self.runtime.focus(&field)?;
        self.type_into(&field, letter.encode_utf8(&mut [0; 4]))?;
        Ok(Some(field))
    }

    /// The last such field in the tree, as with shortcuts, of the popup or dialog the keys go to.
    fn field_for_letters(&self) -> Option<NodeKey> {
        let root = self.runtime.node();
        let focus = self.runtime.ui().focus.as_ref();
        let layered = |node: &&Node| matches!(node.layer, Layer::Popup | Layer::Modal);
        let around = focus.and_then(|focus| root.lineage(focus).into_iter().rfind(layered));
        let within = around.or_else(|| zelazo_behavior::top_modal(root)).unwrap_or(root);
        let mut found = None;
        let mut stack = vec![within];
        while let Some(node) = stack.pop() {
            if node.layout.display == Display::Hidden {
                continue;
            }
            if node.focusing == Focusing::ByTyping && !node.state.read_only && is_text_field(node) && is_focusable(node)
            {
                found = Some(node.key.clone());
            }
            stack.extend(node.children.iter().rev());
        }
        found
    }
}
