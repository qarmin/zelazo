//! What is typed into a node: the kind of text, its capitals and how much of it.

use std::num::NonZeroU32;

use zelazo_ir::{Node, Primitive, TextContent, TextDecoration};

use super::Element;

impl<Msg> Element<Msg> {
    /// The default button: Enter in a one-line field that does not hear `on_submit` presses it, the one nearest to the
    /// field, which is in the same dialog or form. `dialog_buttons` marks its own.
    #[must_use]
    pub fn takes_enter(mut self) -> Self {
        self.node.focusing = zelazo_ir::Focusing::ByEnter;
        self
    }

    /// The kind of text typed here; see [`zelazo_ir::Node::input_mode`].
    #[must_use]
    pub fn input_mode(mut self, mode: zelazo_ir::InputMode) -> Self {
        self.node.input_mode = mode;
        self
    }

    /// Which letters typed here a keyboard offers as capitals; see [`crate::Focused::capital`].
    #[must_use]
    pub fn capitalize(mut self, capitalize: zelazo_ir::Capitalize) -> Self {
        self.node.capitalize = capitalize;
        self
    }

    /// The most characters typing and pasting can bring this text field to, 0 for no limit; see [`zelazo_ir::Node::max_chars`].
    #[must_use]
    pub fn max_chars(mut self, max: u32) -> Self {
        self.node.max_chars = NonZeroU32::new(max);
        self
    }

    /// The letter that with Alt presses this node or gives it the focus, whatever has the focus now; see
    /// [`zelazo_ir::Node::access_key`]. The first such letter of a text node, or of the text inside that names this node (a
    /// button, a check box), is underlined; a label without it (a translation) shows nothing and the key still works.
    #[must_use]
    pub fn access_key(mut self, letter: impl Into<Option<char>>) -> Self {
        self.node.access_key = letter.into();
        if let Some(letter) = self.node.access_key {
            underline(&mut self.node, letter);
        }
        self
    }
}

fn underline(node: &mut Node, letter: char) {
    let name = node.name.clone();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if let Primitive::Text(TextContent::Literal(text)) = &node.kind
            && name
                .as_ref()
                .is_none_or(|name| matches!(name, TextContent::Literal(name) if name == text))
        {
            let place = text
                .char_indices()
                .find(|(_, other)| other.to_lowercase().eq(letter.to_lowercase()));
            if let Some((at, _)) = place {
                node.style.effects.text_decoration.underline_at = TextDecoration::under_character(at).underline_at;
            }
            return;
        }
        // Without a name of its own only the node itself is its label.
        if name.is_some() {
            stack.extend(node.children.iter_mut().rev());
        }
    }
}
