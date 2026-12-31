use std::num::NonZeroU8;

use serde::{Deserialize, Serialize};

use crate::style::Token;

/// Where text stands along one axis of its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Which way text runs, and the rows of a box (`dir` in HTML): a right-to-left area sets a badge "999+" as "+999"
/// and starts its rows at the right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WritingDirection {
    #[default]
    Ltr,
    Rtl,
}

/// Whether `text` has letters of a script written right to left, or a mark that turns the direction: only then can a
/// text stand on its line in another order than its characters.
pub fn has_right_to_left(text: &str) -> bool {
    !text.is_ascii()
        && text.chars().any(|character| {
            matches!(
                character,
                '\u{590}'..='\u{8ff}'
                    | '\u{200f}'
                    | '\u{202b}'
                    | '\u{202e}'
                    | '\u{2067}'
                    | '\u{fb1d}'..='\u{fdff}'
                    | '\u{fe70}'..='\u{feff}'
                    | '\u{10800}'..='\u{10fff}'
                    | '\u{1e800}'..='\u{1efff}'
            )
        })
}

/// What happens to text wider than its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextOverflow {
    /// It breaks into lines.
    #[default]
    Wrap,
    /// One line, cut at the edge of the box.
    Clip,
    /// One line that ends in an ellipsis where it would leave the box.
    Ellipsis,
    /// The lines the text has, none broken and all drawn whole however small their box: past its edges, above and
    /// below a box shorter than they are, as Qt and egui paint a label; the box keeps its size and is not reported
    /// for it. In a container that scrolls sideways it is a block of code (CSS `white-space: pre`).
    Visible,
    /// It breaks into lines, at most this many; the last one ends in an ellipsis when the text goes on (egui's
    /// `max_rows`, CSS `line-clamp`).
    EllipsisAfter(NonZeroU8),
    /// One line that keeps its start and its end and drops the middle for an ellipsis where it would leave the box
    /// (Pango's `ELLIPSIZE_MIDDLE`): a long file name keeps its number and extension in sight.
    EllipsisMiddle,
    /// It breaks into lines, and a word wider than the box goes on in the next line (CSS `overflow-wrap: break-word`):
    /// for text a user types, which has nowhere else to go.
    BreakWords,
}

impl TextOverflow {
    /// The kind of overflow, without the number of lines.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Wrap => 0,
            Self::Clip => 1,
            Self::Ellipsis => 2,
            Self::Visible => 3,
            Self::EllipsisAfter(_) => 4,
            Self::EllipsisMiddle => 5,
            Self::BreakWords => 6,
        }
    }

    /// Whether the text breaks into lines.
    pub const fn wraps(self) -> bool {
        matches!(self, Self::Wrap | Self::BreakWords | Self::EllipsisAfter(_))
    }

    /// Whether only the first line of the text is shown.
    pub const fn is_one_line(self) -> bool {
        matches!(self, Self::Clip | Self::Ellipsis | Self::EllipsisMiddle)
    }

    /// The most lines shown; 0 for no limit.
    pub const fn max_lines(self) -> u8 {
        match self {
            Self::EllipsisAfter(lines) => lines.get(),
            Self::Wrap | Self::BreakWords | Self::Clip | Self::Ellipsis | Self::Visible | Self::EllipsisMiddle => 0,
        }
    }
}

/// How a text node sets its text in its box. A text node is as large as its text unless layout says otherwise
/// (a fixed size, a stretch): only then is there room to align in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TextPlacement {
    /// Every line, across the box.
    pub align: TextAlign,
    /// All the lines together, down the box.
    pub vertical: TextAlign,
    pub overflow: TextOverflow,
    /// The base direction of the text; the nearest node above that names one when not given (`Style::direction`),
    /// else left to right. Under right to left, `Start` is the right edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<WritingDirection>,
}

impl TextPlacement {
    pub const CENTER: Self = Self {
        align: TextAlign::Center,
        vertical: TextAlign::Center,
        overflow: TextOverflow::Wrap,
        direction: None,
    };

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Two bytes that tell every placement apart: how it aligns and overflows, and the most lines it shows.
    pub const fn bits(self) -> u16 {
        (self.align as u16 | (self.vertical as u16) << 2 | (self.overflow.bits() as u16) << 4)
            | (matches!(self.direction, Some(WritingDirection::Rtl)) as u16) << 7
            | (self.overflow.max_lines() as u16) << 8
    }
}

/// What the bytes `start..end` of a text node's text look like, over the look of the whole text; for each property a
/// later span wins where two overlap. The text is still shaped, wrapped and elided as one. A glyph takes the look of
/// the byte its cluster starts at.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextSpan {
    pub start: u32,
    pub end: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Token>,
    /// The family, the size, the weight and the slant; the letter spacing and the advances stay those of the text. One no
    /// larger than the text keeps the lines as high as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<Token>,
    /// A box behind the letters, a little wider than them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Token>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub line_through: bool,
}

impl TextSpan {
    pub fn new(range: std::ops::Range<usize>) -> Self {
        let byte = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        Self {
            start: byte(range.start),
            end: byte(range.end),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn color(mut self, color: impl Into<Token>) -> Self {
        self.color = Some(color.into());
        self
    }

    #[must_use]
    pub fn typography(mut self, typography: impl Into<Token>) -> Self {
        self.typography = Some(typography.into());
        self
    }

    #[must_use]
    pub fn fill(mut self, fill: impl Into<Token>) -> Self {
        self.fill = Some(fill.into());
        self
    }

    #[must_use]
    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    #[must_use]
    pub fn line_through(mut self) -> Self {
        self.line_through = true;
        self
    }

    /// A byte that tells apart which lines are drawn.
    pub const fn lines(&self) -> u8 {
        self.underline as u8 | (self.line_through as u8) << 1
    }
}

/// Lines across a text node's text in its color, as CSS `text-decoration-line`: the underline at the font's underline
/// position, the line-through two thirds of the ascent down from the top of the text (as Chrome, not at the `OS/2`
/// strikeout), both as thick as the font's underline, each over the width of every line. `underline_at` underlines one character instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TextDecoration {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub line_through: bool,
    /// The byte of the text at which the one underlined character starts: the access key in a label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline_at: Option<u32>,
}

impl TextDecoration {
    pub const NONE: Self = Self {
        underline: false,
        line_through: false,
        underline_at: None,
    };
    pub const UNDERLINE: Self = Self {
        underline: true,
        ..Self::NONE
    };
    pub const LINE_THROUGH: Self = Self {
        line_through: true,
        ..Self::NONE
    };

    /// A line under the character that starts at the byte `at`.
    pub fn under_character(at: usize) -> Self {
        Self {
            underline_at: u32::try_from(at).ok(),
            ..Self::NONE
        }
    }

    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }

    /// A number that tells every decoration apart.
    pub const fn bits(self) -> u64 {
        let lines = self.underline as u64 | (self.line_through as u64) << 1;
        match self.underline_at {
            Some(at) => lines | (at as u64 + 1) << 2,
            None => lines,
        }
    }
}
