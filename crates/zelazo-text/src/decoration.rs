use skrifa::FontRef;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::metrics::{Decoration, Metrics};
use zelazo_ir::TextDecoration;

use crate::shaped::{GlyphRun, ShapedText};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecorationLine {
    Underline,
    LineThrough,
}

impl DecorationLine {
    /// CSS paints an underline before the glyphs and a line-through after them.
    pub fn under_glyphs(self) -> bool {
        self == Self::Underline
    }
}

/// One decoration line across one line of text, in pixels of the surface and on whole pixels, so both renderers fill
/// it as the same solid rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorationBar {
    pub line: DecorationLine,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The bars `decoration` draws over `shaped` set at `origin`, across the width of each line, from the text's first
/// font as Chrome draws them: one thickness for both, the font's underline thickness rounded and at least a pixel; the
/// underline at the font's underline position, the line-through two thirds of the ascent down from the top of the
/// text (not at the `OS/2` strikeout position, which Chrome leaves alone), each rounded to whole pixels.
pub fn decoration_bars(shaped: &ShapedText, (x, y): (f32, f32), decoration: TextDecoration) -> Vec<DecorationBar> {
    let Some(run) = shaped.runs.first().filter(|_| !decoration.is_none()) else {
        return Vec::new();
    };
    let font = FontLines::of(run);
    let thickness = font.thickness.round().max(1.0);
    let mut bars = Vec::new();
    for line in shaped.lines.iter().filter(|line| line.width > 0.0) {
        let baseline = (y + line.baseline).round();
        let (left, right) = ((x + line.x).round(), (x + line.x + line.width).round());
        let mut push = |kind, top: f32| {
            bars.push(DecorationBar {
                line: kind,
                x: left,
                y: top,
                width: right - left,
                height: thickness,
            });
        };
        if decoration.underline {
            push(DecorationLine::Underline, baseline + font.underline_below.round());
        }
        if decoration.line_through {
            let top = baseline - font.ascent.round() + 2.0 * font.ascent / 3.0 - thickness / 2.0;
            push(DecorationLine::LineThrough, top.round());
        }
    }
    bars
}

/// What places the lines of a font at a size, in pixels.
struct FontLines {
    ascent: f32,
    /// From the baseline down to the top of the underline.
    underline_below: f32,
    thickness: f32,
}

impl FontLines {
    /// The run's font at its size, or a guess from the size where the font has no underline.
    fn of(run: &GlyphRun) -> Self {
        let size = run.font_size;
        let guess = Self {
            ascent: size * 0.9,
            underline_below: size / 10.0,
            thickness: size / 14.0,
        };
        let Ok(font) = FontRef::from_index(run.face.bytes(), run.face.index) else {
            return guess;
        };
        let coords: Vec<NormalizedCoord> = run
            .face
            .coords()
            .iter()
            .map(|coord| NormalizedCoord::from_bits(*coord))
            .collect();
        let metrics = Metrics::new(&font, Size::new(size), LocationRef::new(&coords));
        let underline = metrics.underline.unwrap_or(Decoration {
            offset: -guess.underline_below,
            thickness: guess.thickness,
        });
        Self {
            ascent: metrics.ascent,
            underline_below: -underline.offset,
            thickness: underline.thickness,
        }
    }
}
