use std::sync::Arc;

use zelazo_ir::{Layer, Node, Token, WritingDirection};
use zelazo_layout::Layout;

/// What flows from a node down to its descendants: the text color and font, as in CSS `color` and `font`, and being
/// disabled or selected, which swap colors for their `-disabled` and `-selected` variants.
/// A node on a layer of its own (a popup of a selected row) is not selected with what it hangs on.
/// Fill, border, radius and elevation never do: a child of a filled card is not filled itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextStyle {
    pub foreground: Option<Token>,
    pub typography: Option<Token>,
    pub disabled: bool,
    pub selected: bool,
    /// The theme the node takes its colors from, when not the window's.
    pub theme: Option<Arc<str>>,
    /// The direction the nearest node names (`Style::direction`).
    pub direction: Option<WritingDirection>,
}

impl TextStyle {
    /// The style of `source` under a parent with `self`.
    pub fn under(&self, source: &Node) -> Self {
        Self {
            foreground: source.style.foreground.clone().or_else(|| self.foreground.clone()),
            typography: source.style.typography.clone().or_else(|| self.typography.clone()),
            disabled: self.disabled || source.state.disabled,
            selected: (self.selected && source.layer == Layer::Base) || source.state.selected,
            theme: match &source.style.effects.theme {
                Some(name) if self.theme.as_deref() != Some(name.as_str()) => Some(Arc::from(name.as_str())),
                _ => self.theme.clone(),
            },
            direction: source.style.effects.direction.or(self.direction),
        }
    }
}

/// The effective text style of every node, indexed like the layout: the node's own value, else its parent's.
pub fn inherited_text_styles(sources: &[&Node], layout: &Layout) -> Vec<TextStyle> {
    let mut styles: Vec<TextStyle> = Vec::with_capacity(sources.len());
    let top = TextStyle::default();
    for (source, placed) in sources.iter().zip(layout.nodes()) {
        let parent = placed.parent.and_then(|index| styles.get(index)).unwrap_or(&top);
        let style = parent.under(source);
        styles.push(style);
    }
    styles
}
