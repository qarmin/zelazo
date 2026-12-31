//! What a press that moves does on a node besides pressing it, as a finger on a touch screen.

use serde::{Deserialize, Serialize};

use crate::digest::Digest;

/// A press that moves further than a tap on this node scrolls it or moves its value, and a release at speed keeps it
/// going and slowing down (Qt `Flickable`, `Tumbler`). Desktop lists keep `Off` and scroll by the wheel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Pan {
    #[default]
    Off,
    /// The node scrolls (`Overflow::Scroll` or `ScrollHidden`) under a dragging pointer, mouse or finger.
    Scroll,
    /// Scrolls as `Scroll` and comes to rest on a multiple of this many units of layout: rows of a wheel.
    ScrollRows(f32),
    /// Scrolls as `Scroll`, and a release turns pages of this many units of layout: on to the next page edge the way
    /// a quick release moves, back to the nearest page after a slow one (Qt `SwipeView`).
    ScrollPages(f32),
    /// Scrolls as `Scroll` (on `rows` as `ScrollRows` when given), and a drag past an end pulls the content on at
    /// half the finger's speed; the release springs it back (Qt `Flickable`'s overshoot). The scroll offset itself
    /// stays at the end: only the drawing goes past it.
    ElasticScroll { rows: Option<f32> },
    /// The node's own value follows the pointer; the node is told through `EventKind::Slide`.
    Value(Box<PanValue>),
    /// The node's own drag (`EventKind::Drag`) goes along this axis only (a slider): a finger that moves across it
    /// scrolls the page instead.
    Along(PanAxis),
    /// The node's own drag (`EventKind::Drag`) is a mouse's: a finger scrolls the box it is in or around, where there is
    /// anything to scroll (a rubber band over a list).
    Yields,
    /// The part a node around this one is dragged by (the thumb of a slider): that node is told that the button
    /// went down on the part, so what is dragged does not jump to the pointer.
    Grip,
}

/// A value that a drag along `axis` moves: one unit of the value per `unit` units of layout.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanValue {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub axis: PanAxis,
    /// Units of layout per unit of value; a negative unit grows the value against the axis, as a wheel whose next row
    /// is below grows when the finger goes up.
    pub unit: f32,
    /// The value comes to rest on whole numbers: the rows of a tumbler.
    #[serde(default)]
    pub whole: bool,
    /// A drag past `min` or `max` goes on at half the finger's speed and the release springs back to the end (Qt
    /// `Tumbler`); without it the value stops at the ends.
    #[serde(default)]
    pub elastic: bool,
    /// The fastest release that counts, in units of layout per second; `zelazo_behavior::MAX_SPEED` without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_speed: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanAxis {
    Horizontal,
    #[default]
    Vertical,
}

impl Pan {
    pub(crate) fn digest(&self, digest: &mut Digest) {
        match self {
            Self::Off => digest.tag(0),
            Self::Scroll => digest.tag(1),
            Self::Grip => digest.tag(6),
            Self::Along(PanAxis::Horizontal) => digest.tag(7),
            Self::Along(PanAxis::Vertical) => digest.tag(8),
            Self::Yields => digest.tag(9),
            Self::ScrollRows(rows) => {
                digest.tag(2);
                digest.float(*rows);
            }
            Self::ScrollPages(page) => {
                digest.tag(5);
                digest.float(*page);
            }
            Self::ElasticScroll { rows } => {
                digest.tag(4);
                digest.float(rows.unwrap_or(-1.0));
            }
            Self::Value(value) => {
                digest.tag(3);
                for number in [value.value, value.min, value.max] {
                    digest.word(number.to_bits());
                }
                digest.float(value.unit);
                digest.float(value.max_speed.unwrap_or(-1.0));
                digest.tag(
                    u8::from(value.elastic) << 2
                        | u8::from(value.whole) << 1
                        | u8::from(value.axis == PanAxis::Horizontal),
                );
            }
        }
    }
}

/// How far from the edge `RevealFocus::NearestWithRoom` brings a node, in a box large enough for it.
pub const REVEAL_ROOM: f32 = 24.0;

/// What a scrolling node does when the keyboard focus moves to a node in it that it hides, or partly hides: a page
/// above an on-screen keyboard brings the field that was just focused out from under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevealFocus {
    /// As `Nearest` for the focus the keyboard or the application moved; a press leaves the page where it is.
    #[default]
    ByKeyboard,
    Off,
    /// Scrolls the least that shows the whole node, or its start when it is larger than the node and does not fill it already.
    Nearest,
    /// As `Nearest`, and up to [`REVEAL_ROOM`] further, so that the node stands clear of an edge that fades or shows a part
    /// of its neighbour. For a node the pointer focused it is `Nearest`: the press must not lose the node under it.
    NearestWithRoom,
    /// Scrolls as far as it goes towards the node: to the end when it lies past the visible part, to the start when
    /// it lies before it (Qt's `Flickable` above a virtual keyboard moved by the keyboard's height).
    End,
}
