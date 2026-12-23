//! What is typed into a node: the kind of text, its capitals and how much of it.

use std::num::NonZeroU32;

use super::Element;

impl<Msg> Element<Msg> {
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
}
