use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::{
    events::{EventKind, EventKinds},
    image_source::ImageSource,
    key::{NodeKey, NodePath},
    layout::LayoutStyle,
    role::Role,
    shape::{Gradient, Polyline},
    state::State,
    style::{Cursor, Layer, Style, Token},
    ties::{Focusing, Ties},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextContent {
    Literal(String),
    Message(String),
}

impl TextContent {
    pub fn is_blank(&self) -> bool {
        match self {
            Self::Literal(text) => text.trim().is_empty(),
            Self::Message(id) => id.is_empty(),
        }
    }
}

impl From<&str> for TextContent {
    fn from(text: &str) -> Self {
        Self::Literal(text.to_owned())
    }
}

impl From<String> for TextContent {
    fn from(text: String) -> Self {
        Self::Literal(text)
    }
}

/// The kind of text a field takes, as HTML's `inputmode`: an on-screen keyboard shows the keys for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InputMode {
    #[default]
    Text,
    /// Numbers with their separators.
    Digits,
    /// A telephone number.
    Phone,
    Email,
    Url,
    /// A secret: no suggestions, no learning; the keyboard may hide what is typed.
    Password,
}

/// When a keyboard offered for a field starts a letter as a capital, as HTML's `autocapitalize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Capitalize {
    #[default]
    None,
    /// The first letter of the text and of every sentence after it.
    Sentences,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Primitive {
    #[default]
    Container,
    Text(TextContent),
    Image(ImageSource),
    Video(String),
    Canvas(String),
    /// A line through points, drawn in the node's foreground color: a series of a chart, an edge of a graph.
    Polyline(Box<Polyline>),
    /// The node's box (with the style's radius) shading from one color to another.
    Gradient(Box<Gradient>),
}

impl Eq for Polyline {}

impl Primitive {
    pub const fn is_leaf_only(&self) -> bool {
        !matches!(self, Self::Container)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub key: NodeKey,
    #[serde(default, skip_serializing_if = "is_default")]
    pub role: Role,
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: Primitive,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<TextContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<Box<TextContent>>,
    #[serde(default, skip_serializing_if = "State::is_default")]
    pub state: State,
    #[serde(default, skip_serializing_if = "is_default")]
    pub listens: EventKinds,
    #[serde(default, skip_serializing_if = "is_default")]
    pub layer: Layer,
    #[serde(default, skip_serializing_if = "LayoutStyle::is_default")]
    pub layout: LayoutStyle,
    #[serde(default, skip_serializing_if = "Style::is_default")]
    pub style: Style,
    /// The pointer's shape over this node and everything in it that does not choose its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<Cursor>,
    /// Other nodes this one belongs with, by their keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ties: Option<Box<Ties>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub focusing: Focusing,
    /// How long the button stays down here before that is a hold, in milliseconds; `HOLD_MS` of `zelazo-app` without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_ms: Option<NonZeroU32>,
    #[serde(default, skip_serializing_if = "crate::Placement::is_flow")]
    pub placement: crate::Placement,
    /// This node is meant to stand out of the box it is in (a badge on the corner of an icon), so it is not content
    /// that overflows.
    #[serde(default, skip_serializing_if = "is_false")]
    pub overhangs: bool,
    /// Acting on this node or anything in it destroys data or changes the device: an explorer leaves it alone.
    #[serde(default, skip_serializing_if = "is_false")]
    pub destructive: bool,
    /// What is typed here, for whoever offers a keyboard to type it with.
    #[serde(default, skip_serializing_if = "is_default")]
    pub input_mode: InputMode,
    /// The most characters (as a user counts them) typing and pasting can bring a text field to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_chars: Option<NonZeroU32>,
    /// The letter that with Alt reaches this node from anywhere in the window: a button, a link, a check box, a tab or a
    /// menu item is pressed, any other node gets the focus, and one with `forward_focus` (the label of a field) hands it on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_key: Option<char>,
    /// Which letters typed here a keyboard offers as capitals.
    #[serde(default, skip_serializing_if = "is_default")]
    pub capitalize: Capitalize,
    /// What a press that moves does here: scroll, or move the node's value.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pan: crate::Pan,
    /// How this node scrolls to a node in it that gets the keyboard focus while hidden.
    #[serde(default, skip_serializing_if = "is_default")]
    pub reveal_focus: crate::RevealFocus,
    /// How far from being in sight this node counts as in view already, in layout units (`EventKind::InView`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub view_margin: u16,
    /// What lies over the top of the box that scrolls this node once the node is at that top (a title that stays there), in
    /// layout units: a node in this one that is scrolled into sight comes out from under it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub covered_above: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Self>,
}

impl Node {
    /// Inlined, as every call copies the whole node once more otherwise.
    #[inline]
    pub fn new(key: impl Into<NodeKey>, role: Role) -> Self {
        Self {
            key: key.into(),
            role,
            kind: Primitive::Container,
            name: None,
            description: None,
            state: State::default(),
            listens: EventKinds::default(),
            layer: Layer::Base,
            layout: LayoutStyle::default(),
            style: Style::default(),
            cursor: None,
            ties: None,
            focusing: Focusing::Whole,
            hold_ms: None,
            placement: crate::Placement::Flow,
            overhangs: false,
            destructive: false,
            input_mode: InputMode::Text,
            max_chars: None,
            access_key: None,
            capitalize: Capitalize::None,
            pan: crate::Pan::Off,
            reveal_focus: crate::RevealFocus::ByKeyboard,
            view_margin: 0,
            covered_above: 0,
            children: Vec::new(),
        }
    }

    #[inline]
    pub fn container(key: impl Into<NodeKey>) -> Self {
        Self::new(key, Role::Group)
    }

    #[inline]
    pub fn text(key: impl Into<NodeKey>, text: impl Into<TextContent>) -> Self {
        Self {
            kind: Primitive::Text(text.into()),
            ..Self::new(key, Role::Label)
        }
    }

    /// Pixels the renderer gets from its assets under `source`, stretched over the node; the node needs a size.
    pub fn image(key: impl Into<NodeKey>, source: impl Into<ImageSource>) -> Self {
        Self {
            kind: Primitive::Image(source.into()),
            ..Self::new(key, Role::Image)
        }
    }

    /// The current frame of the video stream `source`.
    pub fn video(key: impl Into<NodeKey>, source: impl Into<String>) -> Self {
        Self {
            kind: Primitive::Video(source.into()),
            ..Self::new(key, Role::Video)
        }
    }

    /// A line through `points` (in this node's coordinates), `width` wide, in the node's foreground color.
    pub fn polyline(key: impl Into<NodeKey>, points: Vec<[f32; 2]>, width: f32) -> Self {
        Self::line(key, Polyline::new(points, width))
    }

    /// A line with everything a [`Polyline`] can say: dashes, square ends, an arc, a closed outline.
    pub fn line(key: impl Into<NodeKey>, line: Polyline) -> Self {
        Self {
            kind: Primitive::Polyline(Box::new(line)),
            ..Self::new(key, Role::Image)
        }
    }

    /// The node's box shading from `from` to `to` (color tokens or literals) left to right, or top to bottom.
    pub fn gradient(key: impl Into<NodeKey>, from: impl Into<Token>, to: impl Into<Token>, vertical: bool) -> Self {
        Self {
            kind: Primitive::Gradient(Box::new(Gradient {
                from: from.into(),
                to: to.into(),
                vertical,
                via: Vec::new(),
                angle: None,
                shape: crate::GradientShape::Linear,
            })),
            ..Self::new(key, Role::Image)
        }
    }

    /// The node's box shading through `stops` (two or more, evenly spaced) along `angle` degrees clockwise from
    /// left to right.
    pub fn gradient_through(key: impl Into<NodeKey>, stops: Vec<Token>, angle: f32) -> Self {
        let mut stops = stops.into_iter();
        let from = stops.next().unwrap_or_else(|| Token::new("color.accent"));
        let mut via: Vec<Token> = stops.collect();
        let to = via.pop().unwrap_or_else(|| from.clone());
        Self {
            kind: Primitive::Gradient(Box::new(Gradient {
                from,
                to,
                vertical: false,
                via,
                angle: Some(angle),
                shape: crate::GradientShape::Linear,
            })),
            ..Self::new(key, Role::Image)
        }
    }

    /// The node's box shading through `stops` (two or more, evenly spaced) from its centre out to its corners.
    pub fn radial_gradient(key: impl Into<NodeKey>, stops: Vec<Token>) -> Self {
        Self::gradient_through(key, stops, 0.0).shaped(crate::GradientShape::Radial)
    }

    /// The node's box shading through `stops` (two or more, evenly spaced) around its centre, clockwise from `angle`
    /// degrees (0 points right, 90 down); the last stop meets the first there.
    pub fn conic_gradient(key: impl Into<NodeKey>, stops: Vec<Token>, angle: f32) -> Self {
        Self::gradient_through(key, stops, angle).shaped(crate::GradientShape::Conic)
    }

    fn shaped(mut self, shape: crate::GradientShape) -> Self {
        if let Primitive::Gradient(gradient) = &mut self.kind {
            gradient.shape = shape;
        }
        self
    }

    /// Pixels the application draws itself and hands to the renderer under `source`.
    pub fn canvas(key: impl Into<NodeKey>, source: impl Into<String>) -> Self {
        Self {
            kind: Primitive::Canvas(source.into()),
            ..Self::new(key, Role::Canvas)
        }
    }

    #[must_use]
    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    #[must_use]
    pub fn named(mut self, name: impl Into<TextContent>) -> Self {
        self.name = Some(name.into());
        self
    }

    #[must_use]
    pub fn described(mut self, description: impl Into<TextContent>) -> Self {
        self.description = Some(Box::new(description.into()));
        self
    }

    #[must_use]
    pub fn state(mut self, state: State) -> Self {
        self.state = state;
        self
    }

    #[must_use]
    pub fn listening(mut self, event: EventKind) -> Self {
        self.listens.insert(event);
        self
    }

    #[must_use]
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = Some(cursor);
        self
    }

    #[must_use]
    pub fn layer(mut self, layer: Layer) -> Self {
        self.layer = layer;
        self
    }

    #[must_use]
    pub fn layout(mut self, layout: LayoutStyle) -> Self {
        self.layout = layout;
        self
    }

    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    #[must_use]
    pub fn child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    #[must_use]
    pub fn with_children(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children.extend(children);
        self
    }

    /// Whether a press or a hover over this node is its own: it listens, or hands a click on it to another node, or its
    /// letters are selected.
    pub const fn hears_pointer(&self) -> bool {
        self.listens.interactive() || self.forward_focus().is_some() || matches!(self.role, Role::SelectableText)
    }

    /// The node a click here focuses instead; see [`Ties::forward_focus`].
    pub const fn forward_focus(&self) -> Option<&NodeKey> {
        match &self.ties {
            Some(ties) => ties.forward_focus.as_ref(),
            None => None,
        }
    }

    /// The scrolling node what is in this one goes sideways with; see [`Ties::scrolls_with`].
    pub fn scrolls_with(&self) -> Option<&NodeKey> {
        self.ties.as_ref()?.scrolls_with.as_ref()
    }

    /// The node this one was opened by; see [`Ties::owner`].
    pub const fn owner(&self) -> Option<&NodeKey> {
        match &self.ties {
            Some(ties) => ties.owner.as_ref(),
            None => None,
        }
    }

    /// Pre-order walk that does not recurse, so a hostile or buggy deep tree cannot overflow the stack.
    pub fn visit<'a>(&'a self, mut visitor: impl FnMut(&'a Self, &NodePath)) {
        let mut path = NodePath::root(&self.key);
        visitor(self, &path);
        let mut stack: Vec<(&Self, usize)> = vec![(self, 0)];
        while let Some(&(node, next)) = stack.last() {
            let Some(child) = node.children.get(next) else {
                stack.pop();
                path.pop();
                continue;
            };
            if let Some(top) = stack.last_mut() {
                top.1 += 1;
            }
            path.push(child.key.clone(), next);
            visitor(child, &path);
            stack.push((child, 0));
        }
    }

    /// `visit` with only the child indices of the path, which cost nothing to keep per node.
    pub fn visit_indexed<'a>(&'a self, mut visitor: impl FnMut(&'a Self, &[u32])) {
        let mut idx: Vec<u32> = Vec::new();
        visitor(self, &idx);
        let mut stack: Vec<(&Self, usize)> = vec![(self, 0)];
        while let Some(&(node, next)) = stack.last() {
            let Some(child) = node.children.get(next) else {
                stack.pop();
                idx.pop();
                continue;
            };
            if let Some(top) = stack.last_mut() {
                top.1 += 1;
            }
            idx.push(u32::try_from(next).unwrap_or(u32::MAX));
            visitor(child, &idx);
            stack.push((child, 0));
        }
    }

    /// The path of the node at `idx`, as `visit` gives it; `None` when `idx` leads outside the tree.
    pub fn path_at(&self, idx: &[u32]) -> Option<NodePath> {
        let mut path = NodePath::root(&self.key);
        let mut node = self;
        for &index in idx {
            node = node.children.get(usize::try_from(index).ok()?)?;
            path.push(node.key.clone(), usize::try_from(index).ok()?);
        }
        Some(path)
    }

    pub fn find(&self, key: &NodeKey) -> Option<&Self> {
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if node.key == *key {
                return Some(node);
            }
            stack.extend(node.children.iter().rev());
        }
        None
    }

    pub fn find_mut(&mut self, key: &NodeKey) -> Option<&mut Self> {
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if node.key == *key {
                return Some(node);
            }
            stack.extend(node.children.iter_mut().rev());
        }
        None
    }

    /// The nodes from this one down to the node with `key`, both included; empty when there is no such node.
    pub fn lineage(&self, key: &NodeKey) -> Vec<&Self> {
        fn descend<'a>(node: &'a Node, key: &NodeKey, line: &mut Vec<&'a Node>) -> bool {
            line.push(node);
            if node.key == *key || node.children.iter().any(|child| descend(child, key, line)) {
                return true;
            }
            line.pop();
            false
        }
        let mut line = Vec::new();
        descend(self, key, &mut line);
        line
    }

    pub fn at_idx(&self, idx: &[u32]) -> Option<&Self> {
        idx.iter()
            .try_fold(self, |node, &index| node.children.get(usize::try_from(index).ok()?))
    }

    pub fn count(&self) -> usize {
        let mut total = 0;
        self.visit_indexed(|_, _| total += 1);
        total
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[cfg(test)]
#[path = "node_tests.rs"]
mod tests;
