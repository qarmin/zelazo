//! A text field with things in its box beside the text: a unit, an icon, a button that empties it (Qt's
//! `QLineEdit::addAction` and `setClearButtonEnabled`, the input groups of Bootstrap).

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, FocusRing, Justify, LayoutStyle, Node, NodeKey, Role, State, Value,
    WritingDirection,
};

use crate::{
    icons::{Glyph, blank, glyph},
    style::{px, veiled},
    text::muted,
};

const CLEAR_GLYPH: f32 = 14.0;

pub struct InputGroup<'a, Msg> {
    cx: &'a ViewCx,
    field: Element<Msg>,
    before: Vec<Element<Msg>>,
    after: Vec<Element<Msg>>,
    clear: Option<(String, Msg)>,
}

/// Puts `field`, a finished [`text_input`](crate::text_input()) with its handlers, in a box with what
/// [`before`](InputGroup::before) and [`after`](InputGroup::after) add. The box takes the look of the field, and a
/// press on it beside a button goes to the field. Its key is the key of the field and `-group`.
pub fn input_group<Msg: 'static>(cx: &ViewCx, field: Element<Msg>) -> InputGroup<'_, Msg> {
    InputGroup {
        cx,
        field,
        before: Vec::new(),
        after: Vec::new(),
        clear: None,
    }
}

impl<Msg: 'static> InputGroup<'_, Msg> {
    /// An element before the text, after those already there.
    #[must_use]
    pub fn before(mut self, element: Element<Msg>) -> Self {
        self.before.push(element);
        self
    }

    /// An element after the text, after those already there.
    #[must_use]
    pub fn after(mut self, element: Element<Msg>) -> Self {
        self.after.push(element);
        self
    }

    /// A few muted letters before the text that are not part of the value: a currency, `https://`.
    #[must_use]
    pub fn prefix(self, text: impl Into<String>) -> Self {
        let key = format!("{}-prefix", self.field.node().key);
        self.before(muted(&key, text.into()).map_node(rigid))
    }

    /// A few muted letters after the text that are not part of the value: a unit.
    #[must_use]
    pub fn suffix(self, text: impl Into<String>) -> Self {
        let key = format!("{}-suffix", self.field.node().key);
        self.after(muted(&key, text.into()).map_node(rigid))
    }

    /// A cross after everything else that sends `msg` for the application to empty the field; `name` is what a screen
    /// reader says. It shows while there is a text to clear and the field can be changed, and its room stays.
    #[must_use]
    pub fn clear_button(mut self, name: impl Into<String>, msg: Msg) -> Self {
        self.clear = Some((name.into(), msg));
        self
    }

    pub fn build(self) -> Element<Msg> {
        let key = self.field.node().key.clone();
        let disabled = self.field.node().state.disabled;
        let clearable = has_text_to_clear(&self.field.node().state);
        let mut look = zelazo_ir::Style::default();
        let mut padding = Edges::default();
        let (starts, ends) = (!self.before.is_empty(), !self.after.is_empty() || self.clear.is_some());
        let cx = self.cx;
        let (at_left, at_right) = match cx.direction() {
            WritingDirection::Ltr => (starts, ends),
            WritingDirection::Rtl => (ends, starts),
        };
        let field = self.field.map_node(|mut node| {
            look = std::mem::take(&mut node.style);
            node.style = zelazo_ir::Style {
                foreground: look.foreground.clone(),
                ..zelazo_ir::Style::default()
            }
            .focus_ring(FocusRing::Hidden);
            padding = node.layout.padding;
            fill_group(node)
        });
        let beside_unit = if self.after.is_empty() {
            0.0
        } else {
            cx.space(Space::Xs)
        };
        let clear = self.clear.map(|(name, msg)| {
            clear_button(cx, &key, clearable, name, msg).map_node(|mut node| {
                match cx.direction() {
                    WritingDirection::Ltr => node.layout.margin.left = beside_unit,
                    WritingDirection::Rtl => node.layout.margin.right = beside_unit,
                }
                node
            })
        });
        Element::container(NodeKey::joined(key.as_str(), "-group"))
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                align_items: Align::Center,
                padding: Edges {
                    left: if at_left { padding.left } else { 0.0 },
                    right: if at_right { padding.right } else { 0.0 },
                    ..Edges::default()
                },
                ..LayoutStyle::default()
            })
            .style(look)
            .state(State {
                disabled,
                ..State::default()
            })
            .forward_focus(key)
            .with_children(self.before)
            .child(field)
            .with_children(self.after)
            .with_children(clear)
    }
}

fn rigid(mut node: Node) -> Node {
    node.layout.shrink = 0.0;
    node
}

fn has_text_to_clear(state: &State) -> bool {
    !state.disabled && !state.read_only && matches!(&state.value, Some(Value::Text(text)) if !text.is_empty())
}

/// The field takes the room its neighbors leave, and starts as wide as its characters say, not as the text typed into
/// it. Its padding stays: the caret and the selection are placed with it, and it parts the text from the neighbors.
fn fill_group(mut node: Node) -> Node {
    if node.layout.size.width == Dimension::Auto {
        node.layout.size.width = std::mem::take(&mut node.layout.min_size.width);
        node.layout.grow = 1.0;
    }
    node
}

fn clear_button<Msg: 'static>(cx: &ViewCx, field: &NodeKey, shown: bool, name: String, msg: Msg) -> Element<Msg> {
    let key = format!("{field}-clear");
    if !shown {
        return blank(&key, CLEAR_GLYPH);
    }
    Element::new(key.as_str(), Role::Button)
        .named(name)
        .layout(LayoutStyle {
            size: px(CLEAR_GLYPH, CLEAR_GLYPH),
            align_items: Align::Center,
            justify: Justify::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(veiled(cx))
        .cursor(Cursor::Pointer)
        // The field beside it keeps the focus and the caret.
        .keeps_focus()
        .on_press(msg)
        .child(glyph(&format!("{key}-glyph"), Glyph::Close, CLEAR_GLYPH))
}

#[cfg(test)]
#[path = "input_group_tests.rs"]
mod tests;
