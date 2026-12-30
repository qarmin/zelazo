use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zelazo_ir::{GradientShape, LineCap, MediaFit, Sampling, Spin, TextDecoration, TextOverflow, TextPlacement};
use zelazo_layout::Rect;
use zelazo_theme::{Color, Shadow, TextRaster, Typography};

use crate::{fingerprint::Fingerprint, ink::InkReach, radii::Radii};

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands over a reference"
)]
fn is_fill(fit: &MediaFit) -> bool {
    *fit == MediaFit::Fill
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Shadow {
        rect: Rect,
        /// As for the fill it lies under.
        #[serde(rename = "radius")]
        radii: Radii,
        shadow: Shadow,
    },
    /// What the commands before it drew within `rect` (rounded as a fill), blurred by a gaussian of standard
    /// deviation `blur` and multiplied by `tint` (its alpha fades it in and out with the node); it reads what they
    /// drew up to [`backdrop_reach`] beyond `rect`.
    Backdrop {
        rect: Rect,
        #[serde(rename = "radius")]
        radii: Radii,
        blur: f32,
        #[serde(default = "Color::white", skip_serializing_if = "Color::is_white")]
        tint: Color,
    },
    Fill {
        rect: Rect,
        #[serde(rename = "radius")]
        radii: Radii,
        color: Color,
    },
    Stroke {
        rect: Rect,
        #[serde(rename = "radius")]
        radii: Radii,
        width: f32,
        color: Color,
    },
    Text {
        rect: Rect,
        /// The width layout wrapped the text at, when `rect`, rounded to whole pixels, is not as wide, or with some
        /// room for rounding when it is drawn at another scale: the text wraps and elides at it, so it breaks where it
        /// was measured.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wrap: Option<f32>,
        text: String,
        typography: Typography,
        /// Where the text stands in `rect` and what happens when it is wider.
        #[serde(default, skip_serializing_if = "TextPlacement::is_default")]
        placement: TextPlacement,
        color: Color,
        /// Parts of `text` in other colors than `color`, with lines or boxes of their own.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        spans: Vec<SpanPaint>,
        #[serde(default, skip_serializing_if = "TextRaster::is_default")]
        raster: TextRaster,
        /// Lines under or through every line of `text`, in `color`.
        #[serde(default, skip_serializing_if = "TextDecoration::is_none")]
        decoration: TextDecoration,
        /// How far the shaped glyphs reach past `rect`, found by a [`crate::TextInk`]; estimated from the size
        /// when `None`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ink: Option<InkReach>,
    },
    /// `tint` multiplies every pixel: white leaves the image as it is, a color paints a white icon in it (as Slint's
    /// `colorize`), its alpha fades the image.
    Image {
        rect: Rect,
        source: String,
        #[serde(default, skip_serializing_if = "is_fill")]
        fit: MediaFit,
        #[serde(default = "Color::white", skip_serializing_if = "Color::is_white")]
        tint: Color,
        /// How the picture is sampled when it is drawn at another size than its own.
        #[serde(default, skip_serializing_if = "Sampling::is_linear")]
        sampling: Sampling,
    },
    /// A frame of another shape than `rect` goes into it as `fit` says; `tint` as an image's (an opacity above
    /// fades it).
    Video {
        rect: Rect,
        source: String,
        #[serde(default, skip_serializing_if = "is_fill")]
        fit: MediaFit,
        #[serde(default = "Color::white", skip_serializing_if = "Color::is_white")]
        tint: Color,
        /// How a frame is sampled when it is drawn at another size than its own.
        #[serde(default, skip_serializing_if = "Sampling::is_linear")]
        sampling: Sampling,
    },
    Canvas {
        rect: Rect,
        source: String,
        #[serde(default = "Color::white", skip_serializing_if = "Color::is_white")]
        tint: Color,
    },
    /// `rect` with rounded corners shading through `stops` (evenly spaced) along `angle` degrees clockwise from left
    /// to right; the line runs across the whole box, interpolated between the colors as they are, then premultiplied.
    Gradient {
        rect: Rect,
        #[serde(rename = "radius")]
        radii: Radii,
        stops: Vec<Color>,
        angle: f32,
        /// Along `angle`, from the centre out to the farthest corners, or around the centre from `angle`.
        #[serde(default)]
        shape: GradientShape,
    },
    /// The area `points` (window coordinates) enclose, filled; the polygon must not cross itself. `rect` holds it.
    Polygon {
        rect: Rect,
        points: Vec<[f32; 2]>,
        color: Color,
    },
    /// Straight lines through `points` (window coordinates), in strokes where `breaks` lift the pen, with round joins; `rect` holds all of it.
    Polyline {
        rect: Rect,
        points: Vec<[f32; 2]>,
        width: f32,
        closed: bool,
        /// Where in `points` the pen is lifted and the next stroke starts, see `zelazo_ir::strokes`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        breaks: Vec<u32>,
        #[serde(default, skip_serializing_if = "LineCap::is_round")]
        cap: LineCap,
        /// A dash and the gap after it, along the line from its first point.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<[f32; 2]>,
        color: Color,
        /// The line turns on the clock (see `Animator`); `points` are where it is at the start of a turn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turning: Option<Turning>,
    },
    /// `commands`, drawn upright into a layer of their own, drawn turned by `angle` degrees clockwise about `center`;
    /// `rect` holds the whole pixels the turned layer covers (see `turned_rect`).
    Turned {
        rect: Rect,
        angle: f32,
        center: [f32; 2],
        commands: Vec<Arc<Command>>,
    },
}

/// A spin about `center`, in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turning {
    pub center: [f32; 2],
    /// Width of the node's box, the way a sliding line travels.
    pub width: f32,
    pub spin: Spin,
}

/// What the bytes `start..end` of a text command's text are painted with; for each a later span wins where two overlap.
/// Their faces and sizes are in the typography of the command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpanPaint {
    pub start: u32,
    pub end: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// The color of the box behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub line_through: bool,
}

impl SpanPaint {
    /// Whether something but its glyphs is drawn for it: a line or a box.
    pub fn is_marked(&self) -> bool {
        self.fill.is_some() || self.underline || self.line_through
    }

    /// Its colors, to fade them with the text.
    pub(crate) fn colors(&mut self) -> impl Iterator<Item = &mut Color> {
        self.color.iter_mut().chain(&mut self.fill)
    }
}

/// The color of a glyph whose cluster starts at byte `at` of a text in `color` with `spans`.
pub fn glyph_color(color: Color, spans: &[SpanPaint], at: u32) -> Color {
    spans
        .iter()
        .rev()
        .filter(|span| span.start <= at && at < span.end)
        .find_map(|span| span.color)
        .unwrap_or(color)
}

/// The box that holds every point of a line `width` wide, plus a pixel for antialiasing.
pub fn polyline_bounds(points: &[[f32; 2]], width: f32) -> Rect {
    let reach = width.max(0.0) / 2.0 + 1.0;
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for [x, y] in points {
        (left, top, right, bottom) = (left.min(*x), top.min(*y), right.max(*x), bottom.max(*y));
    }
    if points.is_empty() {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    }
    Rect::new(
        left - reach,
        top - reach,
        right - left + 2.0 * reach,
        bottom - top + 2.0 * reach,
    )
}

/// Which of a node's drawings a command is; a node has at most one command per part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Shadow,
    Backdrop,
    Fill,
    Border,
    Focus,
    /// A line inside the focus ring where the ring has the color of the node's fill and would not show.
    FocusInner,
    Content,
    /// The thumbs of a scrolling node's scroll bars, over its content.
    VerticalScrollBar,
    HorizontalScrollBar,
    /// The layer of a turned node and its subtree.
    Turned,
}

/// How far a shadow's blur reaches beyond its box: three box passes of about the blur width, plus the spread.
pub fn shadow_reach(shadow: &Shadow) -> f32 {
    (1.5 * shadow.blur).ceil() + 2.0 + shadow.spread.max(0.0)
}

/// The largest standard deviation a backdrop is blurred with; a larger one blurs as this.
pub const MAX_BACKDROP_BLUR: f32 = 32.0;

/// How far beyond its box a backdrop of standard deviation `blur` reads what lies under it.
pub fn backdrop_reach(blur: f32) -> f32 {
    (3.0 * blur.clamp(0.0, MAX_BACKDROP_BLUR)).ceil()
}

impl Op {
    pub fn rect(&self) -> Rect {
        match self {
            Self::Shadow { rect, .. }
            | Self::Backdrop { rect, .. }
            | Self::Fill { rect, .. }
            | Self::Stroke { rect, .. }
            | Self::Text { rect, .. }
            | Self::Image { rect, .. }
            | Self::Video { rect, .. }
            | Self::Canvas { rect, .. }
            | Self::Gradient { rect, .. }
            | Self::Polygon { rect, .. }
            | Self::Polyline { rect, .. }
            | Self::Turned { rect, .. } => *rect,
        }
    }

    /// Everything the operation can touch: a shadow reaches beyond its rect by its offset, blur and spread.
    pub fn extent(&self) -> Rect {
        match self {
            Self::Shadow { rect, shadow, .. } => {
                let reach = shadow_reach(shadow);
                Rect::new(
                    rect.x + shadow.x - reach,
                    rect.y + shadow.y - reach,
                    rect.width + 2.0 * reach,
                    rect.height + 2.0 * reach,
                )
            }
            Self::Stroke { rect, width, .. } => Rect::new(
                rect.x - width / 2.0,
                rect.y - width / 2.0,
                rect.width + *width,
                rect.height + *width,
            ),
            // A clipped line is cut at its box.
            Self::Text { rect, placement, .. } if placement.overflow == TextOverflow::Clip => *rect,
            Self::Text {
                rect, ink: Some(ink), ..
            } => ink.around(*rect),
            // The ink of a glyph is not held by its advance: an antialiased edge or an overhang reaches past it, and an
            // italic leans a quarter of its height further. Stacked marks (Vietnamese, Thai) rise above the line box
            // and sink below it by up to about a quarter of the size.
            Self::Text { rect, typography, .. } => {
                let overhang = if typography.italic { 3.0 / 8.0 } else { 1.0 / 8.0 };
                let reach = (typography.size * overhang).ceil().max(1.0);
                let rise = (typography.size / 4.0).ceil().max(1.0);
                Rect::new(
                    rect.x - reach,
                    rect.y - rise,
                    rect.width + 2.0 * reach,
                    rect.height + 2.0 * rise,
                )
            }
            other => other.rect(),
        }
    }

    pub(crate) fn fingerprint(&self, hasher: &mut Fingerprint) {
        match self {
            Self::Shadow { rect, radii, shadow } => hasher.tag(0).rect(*rect).radii(*radii).shadow(*shadow),
            Self::Backdrop {
                rect,
                radii,
                blur,
                tint,
            } => hasher.tag(10).rect(*rect).radii(*radii).float(*blur).color(*tint),
            Self::Fill { rect, radii, color } => hasher.tag(1).rect(*rect).radii(*radii).color(*color),
            Self::Stroke {
                rect,
                radii,
                width,
                color,
            } => hasher.tag(2).rect(*rect).radii(*radii).float(*width).color(*color),
            Self::Text {
                rect,
                wrap,
                text,
                typography,
                placement,
                color,
                spans,
                raster,
                decoration,
                ink,
            } => {
                hasher.tag(3).rect(*rect);
                // Only a text wrapped at another width adds to the hash: other texts keep their hashes.
                if let Some(wrap) = wrap {
                    hasher.float(*wrap);
                }
                hasher
                    .text(text)
                    .typography(typography)
                    .number(u32::from(placement.bits()))
                    .tag(raster.hinting as u8)
                    .tag(raster.coverage.tag())
                    .color(*color);
                for span in spans {
                    hasher.number(span.start).number(span.end);
                    hasher.tag(u8::from(span.underline) | u8::from(span.line_through) << 1);
                    for color in [span.color, span.fill] {
                        hasher.tag(u8::from(color.is_some()));
                        if let Some(color) = color {
                            hasher.color(color);
                        }
                    }
                }
                // Only a decorated text, or one on whole pixels, adds a byte, so the hashes of others stay what they were.
                if !decoration.is_none() {
                    let letter = decoration.underline_at;
                    hasher.tag(
                        u8::from(decoration.underline)
                            | u8::from(decoration.line_through) << 1
                            | u8::from(letter.is_some()) << 2,
                    );
                    if let Some(at) = letter {
                        hasher.number(at);
                    }
                }
                if !raster.position.is_quarter() {
                    hasher.tag(0xA0);
                }
                if let Some(ink) = ink {
                    hasher.float(ink.left).float(ink.top).float(ink.right).float(ink.bottom);
                }
                hasher
            }
            Self::Image {
                rect,
                source,
                fit,
                tint,
                sampling,
            } => hasher
                .tag(4)
                .rect(*rect)
                .text(source)
                .tag(fit.bits())
                .color(*tint)
                .tag(sampling.bits()),
            Self::Video {
                rect,
                source,
                fit,
                tint,
                sampling,
            } => hasher
                .tag(5)
                .rect(*rect)
                .text(source)
                .tag(fit.bits())
                .color(*tint)
                .tag(sampling.bits()),
            Self::Canvas { rect, source, tint } => hasher.tag(6).rect(*rect).text(source).color(*tint),
            Self::Gradient {
                rect,
                radii,
                stops,
                angle,
                shape,
            } => {
                hasher.tag(9).rect(*rect).radii(*radii).float(*angle).tag(*shape as u8);
                for stop in stops {
                    hasher.color(*stop);
                }
                hasher
            }
            Self::Polygon { rect, points, color } => {
                hasher.tag(8).rect(*rect).color(*color);
                for [x, y] in points {
                    hasher.float(*x).float(*y);
                }
                hasher
            }
            Self::Turned {
                rect,
                angle,
                center: [x, y],
                commands,
            } => {
                hasher.tag(11).rect(*rect).float(*angle).float(*x).float(*y);
                for command in commands {
                    hasher.text(command.key.as_str()).tag(command.part as u8);
                    let [low, high] = [command.hash as u32, (command.hash >> 32) as u32];
                    hasher.number(low).number(high);
                }
                hasher
            }
            Self::Polyline {
                rect,
                points,
                width,
                closed,
                breaks,
                cap,
                dash,
                color,
                turning,
            } => {
                hasher
                    .tag(7)
                    .rect(*rect)
                    .float(*width)
                    .color(*color)
                    .tag(u8::from(*closed))
                    .tag(*cap as u8)
                    .tag(u8::from(dash.is_some()));
                for length in dash.iter().flatten() {
                    hasher.float(*length);
                }
                hasher.tag(u8::from(turning.is_some()));
                if let Some(Turning {
                    center: [x, y],
                    width,
                    spin,
                }) = turning
                {
                    hasher
                        .float(*x)
                        .float(*y)
                        .float(*width)
                        .tag(u8::from(spin.slide))
                        .number(spin.turn_ms.get())
                        .number(u32::from(spin.steps.get()));
                }
                hasher.number(breaks.len() as u32);
                for at in breaks {
                    hasher.number(*at);
                }
                for [x, y] in points {
                    hasher.float(*x).float(*y);
                }
                hasher
            }
        };
    }
}

pub use crate::command::Command;

#[cfg(test)]
#[path = "op_tests.rs"]
mod tests;
