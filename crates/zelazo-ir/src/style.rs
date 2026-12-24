use std::borrow::Cow;

use serde::{Deserialize, Serialize};

pub use crate::corners::{Corner, Corners};
use crate::{
    BorderOpening, Side,
    style_repr::{EffectsSlot, StyleRepr},
    text_style::{TextAlign, TextDecoration, TextOverflow, TextSpan, WritingDirection},
};

/// Name of a design token (for example `color.surface`); the theme resolves it, the IR only carries it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Token(Cow<'static, str>);

impl Token {
    /// A `&'static str` name, as every theme constant is, is kept without a copy: views build many tokens a frame.
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name, when the token borrows it for the whole program.
    pub(crate) fn as_static(&self) -> Option<&'static str> {
        match self.0 {
            Cow::Borrowed(name) => Some(name),
            Cow::Owned(_) => None,
        }
    }
}

impl From<&str> for Token {
    fn from(name: &str) -> Self {
        Self::new(name.to_owned())
    }
}

impl From<String> for Token {
    fn from(name: String) -> Self {
        Self::new(name)
    }
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Width of the line a `border` paints when the style names no `border_width`, inside the node's rectangle; a node
/// that clips keeps its children off it.
pub const BORDER_WIDTH: f32 = 1.0;

/// Pixels of layout in a style. Equal when the bits are: a style is hashed and compared, which a bare float is not.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Px(pub f32);

impl PartialEq for Px {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Px {}

impl std::hash::Hash for Px {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

impl From<f32> for Px {
    fn from(value: f32) -> Self {
        Self(value)
    }
}

/// Where a node is drawn against where layout put it: scaled by `scale` and turned by `angle` degrees clockwise about
/// the middle of its box, then moved by `x` and `y`, with everything in it (CSS `transform: translate() rotate()
/// scale()`). Painting and the pointer only: layout and clipping still use the box. With a motion token of its own the
/// node moves to a new place, scale and angle instead of jumping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Transform {
    pub x: Px,
    pub y: Px,
    pub scale: Px,
    /// Set, even to 0, the node and its subtree are drawn into a layer of their own that is drawn turned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<Px>,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: Px(0.0),
            y: Px(0.0),
            scale: Px(1.0),
            angle: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "StyleRepr", into = "StyleRepr")]
pub struct Style {
    pub fill: Option<Token>,
    pub foreground: Option<Token>,
    pub border: Option<Token>,
    pub radius: Option<Token>,
    pub typography: Option<Token>,
    /// Variant, elevation, motion and opacity, rare enough to live behind a pointer and keep every node small.
    pub effects: EffectsSlot,
}

impl Style {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Drawn moved by `x` and `y` from where layout put the node, with its subtree; see [`Transform`].
    #[must_use]
    pub fn translate(mut self, x: f32, y: f32) -> Self {
        let transform = self.effects.transform.get_or_insert_default();
        (transform.x, transform.y) = (Px(x), Px(y));
        self
    }

    /// Drawn `scale` times larger about the middle of the node's box, with its subtree; see [`Transform`].
    #[must_use]
    pub fn scale(mut self, scale: f32) -> Self {
        self.effects.transform.get_or_insert_default().scale = Px(scale);
        self
    }

    /// Drawn turned by `degrees` clockwise about the middle of the node's box, with its subtree; see [`Transform`].
    /// The subtree is drawn upright into a picture of its own, which is then drawn turned; also at 0, so a node that
    /// turns with a motion turns from and back to upright smoothly.
    #[must_use]
    pub fn rotate(mut self, degrees: f32) -> Self {
        self.effects.transform.get_or_insert_default().angle = Some(Px(degrees));
        self
    }

    /// With a motion of its own, the node appears drawn moved by `x` and `y` and slides from there to its place (a
    /// toast coming in from below), as its colors fade in; not in the window's first frame.
    #[must_use]
    pub fn enter_from(mut self, x: f32, y: f32) -> Self {
        let enter = self.effects.enter.get_or_insert_default();
        (enter.x, enter.y) = (Px(x), Px(y));
        self
    }

    /// The direction of the text of the node and its subtree (`dir` in HTML): right to left sets "999+" as "+999" and
    /// aligns `Start` to the right. Rows built with `zelazo_widgets::row` in such a subtree start at the right.
    #[must_use]
    pub fn direction(mut self, direction: WritingDirection) -> Self {
        self.effects.direction = Some(direction);
        self
    }

    /// With a motion of its own, the node goes from where it was laid out to where it is now, growing or shrinking
    /// from its old size, instead of jumping there: a label that moves into another box (a shared element). Its key
    /// must stay the same. Scrolled or moved with the scrolling box it is in, it goes along at once.
    #[must_use]
    pub fn travels(mut self) -> Self {
        self.effects.travel = Travel::Grows;
        self
    }

    /// Like `travels`, for a node that only changes its place, as a row of a list does when another comes or goes: it
    /// slides there from its old corner and has its new size at once, so nothing moves while the window gets wider.
    #[must_use]
    pub fn glides(mut self) -> Self {
        self.effects.travel = Travel::Glides;
        self
    }

    /// With a motion of its own, the node appears drawn `scale` times its size and grows or shrinks from there.
    #[must_use]
    pub fn enter_scale(mut self, scale: f32) -> Self {
        self.effects.enter.get_or_insert_default().scale = Px(scale);
        self
    }

    /// The node and its subtree take their colors from the theme of this name, which a view registers with
    /// `ViewCx::themed` (that also sets this on the subtree it builds).
    #[must_use]
    pub fn themed(mut self, name: impl Into<String>) -> Self {
        self.effects.theme = Some(name.into());
        self
    }

    /// What the nodes under the box draw shows through it blurred, a gaussian of this standard deviation in pixels
    /// (CSS `backdrop-filter: blur()`); a translucent fill over it makes a frosted panel.
    #[must_use]
    pub fn backdrop_blur(mut self, pixels: f32) -> Self {
        self.effects.backdrop_blur = Some(Px(pixels));
        self
    }

    /// An image scaled from its own size shows its nearest pixels instead of blending them (CSS
    /// `image-rendering: pixelated`).
    #[must_use]
    pub fn pixelated(mut self) -> Self {
        self.effects.sampling = Some(Sampling::Nearest);
        self
    }

    /// The border in dashes `dash` long with gaps `gap` long between them (CSS `border-style: dashed`).
    #[must_use]
    pub fn border_dash(mut self, dash: f32, gap: f32) -> Self {
        self.effects.border_dash = Some([Px(dash), Px(gap)]);
        self
    }

    /// The border open along its top edge from `start` pixels right of the box's left edge, `length` pixels long: the
    /// outline of a text field around its floating label.
    #[must_use]
    pub fn border_gap(mut self, start: f32, length: f32) -> Self {
        self.effects.border_open = Some(BorderOpening::Gap {
            start: Px(start),
            length: Px(length),
        });
        self
    }

    /// The border only along the sides from `first` clockwise to `last` (CSS `border-bottom` and the like); a rounded
    /// corner at an open end is drawn halfway.
    #[must_use]
    pub fn border_sides(mut self, first: Side, last: Side) -> Self {
        self.effects.border_open = Some(BorderOpening::Sides { first, last });
        self
    }

    /// The `border` this many pixels wide instead of [`BORDER_WIDTH`].
    #[must_use]
    pub fn border_width(mut self, pixels: f32) -> Self {
        self.effects.border_width = Some(Px(pixels));
        self
    }

    /// Where a text node sets its text across its box.
    #[must_use]
    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.effects.text.get_or_insert_default().align = align;
        self
    }

    /// Where a text node sets its lines down its box.
    #[must_use]
    pub fn text_vertical(mut self, vertical: TextAlign) -> Self {
        self.effects.text.get_or_insert_default().vertical = vertical;
        self
    }

    /// One line, cut or ending in an ellipsis, instead of wrapping.
    #[must_use]
    pub fn text_overflow(mut self, overflow: TextOverflow) -> Self {
        self.effects.text.get_or_insert_default().overflow = overflow;
        self
    }

    /// The text drawn `pixels` lower than its box sets it (higher for a negative value); see `Effects::text_shift`.
    #[must_use]
    pub fn text_shift(mut self, pixels: f32) -> Self {
        self.effects.text_shift = Some(Px(pixels));
        self
    }

    /// Lines drawn under or through a text node's text, in its color; see [`TextDecoration`].
    #[must_use]
    pub fn text_decoration(mut self, decoration: TextDecoration) -> Self {
        self.effects.text_decoration = decoration;
        self
    }

    /// The bytes `range` of a text node's text in `color` instead of the foreground; see [`TextSpan`].
    #[must_use]
    pub fn text_color(mut self, range: std::ops::Range<usize>, color: impl Into<Token>) -> Self {
        self.effects.text_spans.push(TextSpan::new(range, color));
        self
    }

    /// How each corner is rounded: by the `radius`, square, or by a radius of its own (`Corners::radii`).
    #[must_use]
    pub fn corners(mut self, corners: Corners) -> Self {
        self.effects.corners = Some(corners);
        self
    }

    /// How a video node puts a frame of another shape into its box.
    #[must_use]
    pub fn fit(mut self, fit: MediaFit) -> Self {
        self.effects.fit = Some(fit);
        self
    }

    /// Whether the theme's focus ring goes around the node when it has visible focus.
    #[must_use]
    pub fn focus_ring(mut self, ring: FocusRing) -> Self {
        self.effects.focus_ring = Some(ring);
        self
    }

    /// Painted as if the pointer were over it or held down on it, or as if it had the keyboard focus, wherever the
    /// pointer and the focus are, also when nothing listens on it.
    #[must_use]
    pub fn shown_as(mut self, shown: Shown) -> Self {
        self.effects.shown = Some(shown);
        self
    }

    /// A part of a control: it takes the theme's `-hover` and `-pressed` colors together with the nearest ancestor that
    /// hears the pointer (or is shown as hovered or pressed), and none while that one is disabled.
    #[must_use]
    pub fn part(mut self) -> Self {
        self.effects.part = true;
        self
    }

    /// The pointer never lights this node, although it listens to it: the frame of a list lights its rows instead.
    #[must_use]
    pub fn steady(mut self) -> Self {
        self.effects.steady = true;
        self
    }

    /// The pointer changes the fill and the text of this field too (`-hover`, `-pressed`), not only its border: a combo
    /// box that looks like a button, as in Slint and on Windows.
    #[must_use]
    pub fn lit_whole(mut self) -> Self {
        self.effects.lit_whole = true;
        self
    }
}

/// The look a node takes under the pointer or with the keyboard focus, kept without either: a gallery shows a widget
/// hovered, pressed and focused side by side, with the same `-hover` and `-pressed` variants the pointer would bring
/// and the focus ring the keyboard would.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    Hovered,
    Pressed,
    Focused,
}

impl Shown {
    pub fn bits(self) -> u8 {
        match self {
            Self::Hovered => 0,
            Self::Pressed => 1,
            Self::Focused => 2,
        }
    }
}

/// How a node with a motion of its own gets to where it is laid out now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Travel {
    /// It is there at once.
    #[default]
    Jumps,
    /// From its old box, growing or shrinking from its old size.
    Grows,
    /// From its old corner, at its new size.
    Glides,
}

impl Travel {
    pub fn bits(self) -> u8 {
        match self {
            Self::Jumps => 0,
            Self::Grows => 1,
            Self::Glides => 2,
        }
    }

    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde calls it with a reference")]
    pub(crate) fn is_jump(&self) -> bool {
        *self == Self::Jumps
    }
}

/// A node that marks its own focus (the line under a text field turning thicker) hides the theme's ring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusRing {
    #[default]
    Shown,
    Hidden,
    /// Runs round the node's first child (the box of a checkbox, the track of a switch) and not round the whole node,
    /// label included.
    Mark,
}

impl FocusRing {
    pub fn bits(self) -> u8 {
        match self {
            Self::Shown => 0,
            Self::Hidden => 1,
            Self::Mark => 2,
        }
    }
}

/// How a picture of one shape goes into a box of another (CSS `object-fit`, Qt `Image.fillMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaFit {
    /// Stretched over the whole box.
    #[default]
    Fill,
    /// As large as the box allows, whole, centred; the rest of the box is left as it is (`PreserveAspectFit`).
    Contain,
    /// As small as covers the whole box, centred; what sticks out is cut off (`PreserveAspectCrop`).
    Cover,
}

impl MediaFit {
    /// Where a picture `width` by `height` is drawn for a box `rect` (`[x, y, width, height]`).
    pub fn place(self, rect: [f32; 4], (width, height): (u32, u32)) -> [f32; 4] {
        let [x, y, w, h] = rect;
        if width == 0 || height == 0 {
            return rect;
        }
        let (across, down) = (w / width as f32, h / height as f32);
        let scale = match self {
            Self::Fill => return rect,
            Self::Contain => across.min(down),
            Self::Cover => across.max(down),
        };
        let (drawn_w, drawn_h) = (width as f32 * scale, height as f32 * scale);
        [x + (w - drawn_w) / 2.0, y + (h - drawn_h) / 2.0, drawn_w, drawn_h]
    }

    pub fn bits(self) -> u8 {
        match self {
            Self::Fill => 0,
            Self::Contain => 1,
            Self::Cover => 2,
        }
    }
}

/// How a picture scaled to another size than its own is sampled (CSS `image-rendering`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampling {
    /// Blended between the nearest pixels: smooth.
    #[default]
    Linear,
    /// The nearest pixel: pixel art and icons stay sharp blocks (`pixelated`).
    Nearest,
}

impl Sampling {
    pub fn bits(self) -> u8 {
        match self {
            Self::Linear => 0,
            Self::Nearest => 1,
        }
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_linear(&self) -> bool {
        *self == Self::Linear
    }
}

/// The shape of the mouse pointer over a node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Cursor {
    #[default]
    Arrow,
    /// Over text that can be edited or selected.
    Text,
    /// A hand, over a link.
    Pointer,
    Move,
    Grab,
    Grabbing,
    /// Dragging moves a boundary left and right, such as the edge of a table column.
    ColResize,
    /// Dragging moves a boundary up and down.
    RowResize,
    NotAllowed,
    Crosshair,
    Wait,
    /// The top or bottom edge of a window resizes it.
    NsResize,
    /// The left or right edge of a window resizes it.
    EwResize,
    /// The top left or bottom right corner of a window resizes it.
    NwseResize,
    /// The top right or bottom left corner of a window resizes it.
    NeswResize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Layer {
    #[default]
    Base,
    Popup,
    Modal,
    /// An on-screen keyboard (Qt `InputPanel`): above dialogs, but no focus scope, and a press on it is outside
    /// nothing, so it types into a dialog's field without closing the dialog.
    Keyboard,
    Tooltip,
    Drag,
}

#[cfg(test)]
#[path = "style_tests.rs"]
mod tests;
