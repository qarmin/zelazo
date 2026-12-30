use serde::{Deserialize, Serialize};

use crate::layout_repr::{GridSlot, LayoutStyleRepr};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Dimension {
    #[default]
    Auto,
    Px(f32),
    Percent(f32),
}

impl Dimension {
    pub fn is_finite(self) -> bool {
        match self {
            Self::Auto => true,
            Self::Px(value) | Self::Percent(value) => value.is_finite(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size<T> {
    pub width: T,
    pub height: T,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edges<T> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl Edges<f32> {
    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub const fn symmetric(vertical: f32, horizontal: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Display {
    #[default]
    Flex,
    Block,
    /// Children in the tracks of `columns` and `rows`, placed by `grid_column` and `grid_row` or one cell after another.
    Grid,
    Hidden,
}

/// How much room a tree is given when a view asks how large it would be (`ViewCx::measure`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// As little width as it takes before something is cut or reaches out of it: a text is as wide as its longest word,
    /// one that ends in an ellipsis needs none, and what scrolls sideways, or is as wide as a part of its place and has a
    /// least width in pixels, needs that least width, as a text area does.
    Narrowest,
    /// This much width: the height then says how tall the wrapped texts are; what scrolls downwards, or is as tall as a
    /// part of its place and has a least height in pixels, adds that least height.
    Width(f32),
    /// As much as it likes: no text wraps, what scrolls is as large as its content.
    Unlimited,
}

/// The size of one grid column or row.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Track {
    Px(f32),
    Percent(f32),
    /// A share of the room left after the other tracks, like CSS `fr`.
    Fr(f32),
    Auto,
    MinContent,
    MaxContent,
}

impl Track {
    pub fn is_finite(self) -> bool {
        match self {
            Self::Px(value) | Self::Percent(value) | Self::Fr(value) => value.is_finite(),
            Self::Auto | Self::MinContent | Self::MaxContent => true,
        }
    }
}

/// Where a child of a grid goes on one axis: from grid line `start` (1 is the first, negative counts from the end)
/// across `span` tracks. No start means the next free cell; a span of 0 counts as 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GridPlace {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<i16>,
    #[serde(skip_serializing_if = "is_default")]
    pub span: u16,
}

impl GridPlace {
    pub const fn at(start: i16) -> Self {
        Self {
            start: Some(start),
            span: 1,
        }
    }

    pub const fn spanning(start: i16, span: u16) -> Self {
        Self {
            start: Some(start),
            span,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FlexDirection {
    #[default]
    Row,
    Column,
    RowReverse,
    ColumnReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Align {
    #[default]
    Stretch,
    Start,
    End,
    Center,
    Baseline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Justify {
    #[default]
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Position {
    #[default]
    Relative,
    Absolute,
    /// Out of the flow and against the window whatever its parent is (CSS `position: fixed`): its inset and
    /// percentages are of the window, and it does not widen what its ancestors scroll.
    Fixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Overflow {
    #[default]
    Visible,
    Clip,
    Scroll,
    /// Scrolls like `Scroll` and shows no scroll bar: a band moved by a drag, the wheel or the view's own arrows.
    ScrollHidden,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "LayoutStyleRepr", into = "LayoutStyleRepr")]
pub struct LayoutStyle {
    pub display: Display,
    pub direction: FlexDirection,
    pub wrap: bool,
    pub gap: f32,
    pub padding: Edges<f32>,
    pub margin: Edges<f32>,
    pub size: Size<Dimension>,
    pub min_size: Size<Dimension>,
    pub max_size: Size<Dimension>,
    pub grow: f32,
    pub shrink: f32,
    pub basis: Dimension,
    pub align_items: Align,
    pub align_self: Option<Align>,
    pub justify: Justify,
    pub position: Position,
    pub inset: Edges<Option<f32>>,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    /// Width over height (CSS `aspect-ratio`): a side left `Auto` follows the other, so a box of a camera's 16 / 9
    /// fills its column at the picture's shape and things placed over it in percent land on the same spot of the
    /// picture at any size. Not positive means none.
    pub aspect_ratio: Option<f32>,
    /// Grid tracks and placement, rare enough to live behind a pointer and keep every node small.
    pub grid: GridSlot,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            display: Display::default(),
            direction: FlexDirection::default(),
            wrap: false,
            gap: 0.0,
            padding: Edges::default(),
            margin: Edges::default(),
            size: Size::default(),
            min_size: Size::default(),
            max_size: Size::default(),
            grow: 0.0,
            shrink: 1.0,
            basis: Dimension::Auto,
            align_items: Align::default(),
            align_self: None,
            justify: Justify::default(),
            position: Position::default(),
            inset: Edges::default(),
            overflow_x: Overflow::default(),
            overflow_y: Overflow::default(),
            aspect_ratio: None,
            grid: GridSlot::default(),
        }
    }
}

impl LayoutStyle {
    /// On a box that scrolls down: the height of all it holds with its padding, for contents of which an `f32` size no
    /// longer tells the pixel (above 16.7 million). It decides how far the box scrolls.
    pub fn scrolled_height(&self) -> Option<f64> {
        self.grid.scrolled_height
    }

    #[must_use]
    pub fn with_scrolled_height(mut self, height: Option<f64>) -> Self {
        if height != self.scrolled_height() {
            self.grid.scrolled_height = height;
        }
        self
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_finite(&self) -> bool {
        // `x * 0.0` is 0 for a finite x and NaN otherwise, so the sum is 0 exactly when every number is finite.
        let zero = |value: f32| value * 0.0;
        let edges = |e: &Edges<f32>| zero(e.top) + zero(e.right) + zero(e.bottom) + zero(e.left);
        let inset = |value: Option<f32>| value.map_or(0.0, zero);
        let dimension = |value: Dimension| match value {
            Dimension::Auto => 0.0,
            Dimension::Px(value) | Dimension::Percent(value) => zero(value),
        };
        let size = |s: Size<Dimension>| dimension(s.width) + dimension(s.height);
        let sum = zero(self.gap)
            + zero(self.grow)
            + zero(self.shrink)
            + edges(&self.padding)
            + edges(&self.margin)
            + inset(self.inset.top)
            + inset(self.inset.right)
            + inset(self.inset.bottom)
            + inset(self.inset.left)
            + inset(self.aspect_ratio)
            + self
                .scrolled_height()
                .map_or(0.0, |height| if height.is_finite() { 0.0 } else { f32::NAN })
            + size(self.size)
            + size(self.min_size)
            + size(self.max_size)
            + dimension(self.basis);
        sum == 0.0
            && [&self.grid.columns, &self.grid.rows, &self.grid.auto_rows]
                .into_iter()
                .flatten()
                .all(|track| track.is_finite())
    }
}

pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

pub(crate) fn one() -> f32 {
    1.0
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
pub(crate) fn is_one(value: &f32) -> bool {
    value.to_bits() == 1.0f32.to_bits()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_style_serializes_to_an_empty_object() {
        assert_eq!(serde_json::to_string(&LayoutStyle::default()).unwrap(), "{}");
        assert!(LayoutStyle::default().is_default());
    }

    #[test]
    fn only_non_default_fields_are_written_and_read_back() {
        let style = LayoutStyle {
            direction: FlexDirection::Column,
            gap: 8.0,
            padding: Edges::all(12.0),
            size: Size {
                width: Dimension::Px(320.0),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        let json = serde_json::to_string(&style).unwrap();
        assert!(json.contains("\"direction\":\"column\""));
        assert!(json.contains("\"shrink\":0.0"));
        assert!(!json.contains("grow"));
        assert_eq!(serde_json::from_str::<LayoutStyle>(&json).unwrap(), style);
    }

    #[test]
    fn missing_shrink_means_one_and_unknown_fields_fail() {
        let style: LayoutStyle = serde_json::from_str("{}").unwrap();
        assert_eq!(style.shrink.to_bits(), 1.0f32.to_bits());
        serde_json::from_str::<LayoutStyle>("{\"colour\": 1}").unwrap_err();
    }

    #[test]
    fn non_finite_numbers_are_detected_everywhere() {
        let mut style = LayoutStyle::default();
        assert!(style.is_finite());
        style.size.width = Dimension::Percent(f32::NAN);
        assert!(!style.is_finite());
        style = LayoutStyle {
            inset: Edges {
                left: Some(f32::INFINITY),
                ..Edges::default()
            },
            ..LayoutStyle::default()
        };
        assert!(!style.is_finite());
    }

    #[test]
    fn a_non_finite_number_in_any_field_makes_the_style_not_finite() {
        let setters: [fn(&mut LayoutStyle, f32); 13] = [
            |s, v| s.gap = v,
            |s, v| s.grow = v,
            |s, v| s.shrink = v,
            |s, v| s.padding.left = v,
            |s, v| s.margin.bottom = v,
            |s, v| s.inset.top = Some(v),
            |s, v| s.size.width = Dimension::Px(v),
            |s, v| s.min_size.height = Dimension::Percent(v),
            |s, v| s.max_size.width = Dimension::Px(v),
            |s, v| s.basis = Dimension::Percent(v),
            |s, v| s.grid.columns = vec![Track::Fr(v)],
            |s, v| s.grid.rows = vec![Track::Px(v)],
            |s, v| s.grid.auto_rows = vec![Track::Percent(v)],
        ];
        for set in setters {
            for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut style = LayoutStyle::default();
                set(&mut style, value);
                assert!(!style.is_finite(), "{style:?}");
            }
            let mut style = LayoutStyle::default();
            set(&mut style, f32::MAX);
            assert!(style.is_finite(), "{style:?}");
        }
    }
}
