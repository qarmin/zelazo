use skrifa::{
    FontRef,
    instance::{LocationRef, NormalizedCoord, Size},
    metrics::{Decoration, Metrics},
};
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
/// text (not at the `OS/2` strikeout position, which Chrome leaves alone), each rounded to whole pixels. A single
/// underlined character has a bar as wide as its glyph; one that is not shown (cut off by an ellipsis) has none.
pub fn decoration_bars(shaped: &ShapedText, (x, y): (f32, f32), decoration: TextDecoration) -> Vec<DecorationBar> {
    let Some(run) = shaped.runs.first().filter(|_| !decoration.is_none()) else {
        return Vec::new();
    };
    let font = FontLines::of(run);
    let thickness = font.thickness.round().max(1.0);
    let mut bars = Vec::new();
    for (index, line) in shaped.lines.iter().enumerate().filter(|(_, line)| line.width > 0.0) {
        let baseline = (y + line.baseline).round();
        let (left, right) = ((x + line.x).round(), (x + line.x + line.width).round());
        let mut push = |kind, (left, right): (f32, f32), top: f32| {
            bars.push(DecorationBar {
                line: kind,
                x: left,
                y: top,
                width: right - left,
                height: thickness,
            });
        };
        let under = baseline + font.underline_below.round();
        if decoration.underline {
            push(DecorationLine::Underline, (left, right), under);
        } else if let Some((from, to)) = decoration.underline_at.and_then(|at| character_span(shaped, index, at)) {
            push(DecorationLine::Underline, ((x + from).round(), (x + to).round()), under);
        }
        if decoration.line_through {
            let top = baseline - font.ascent.round() + 2.0 * font.ascent / 3.0 - thickness / 2.0;
            push(DecorationLine::LineThrough, (left, right), top.round());
        }
    }
    bars
}

/// The left and right end, on line `index`, of the glyphs of the character at the byte `at`: from their origin to the
/// next glyph's, or to the end of the line.
fn character_span(shaped: &ShapedText, index: usize, at: u32) -> Option<(f32, f32)> {
    let line = shaped.lines.get(index)?;
    if !line.text.contains(&usize::try_from(at).ok()?) || shaped.hidden.contains(&at) {
        return None;
    }
    let glyphs = || {
        shaped
            .runs
            .iter()
            .filter(|run| run.line == index)
            .flat_map(|run| &run.glyphs)
    };
    // A ligature stands for all its characters under the byte of the first.
    let cluster = glyphs().map(|glyph| glyph.text).filter(|text| *text <= at).max()?;
    let left = glyphs()
        .filter(|glyph| glyph.text == cluster)
        .map(|glyph| glyph.x)
        .reduce(f32::min)?;
    let right = glyphs()
        .filter(|glyph| glyph.text != cluster && glyph.x > left)
        .map(|glyph| glyph.x)
        .fold(line.x + line.width, f32::min);
    (right > left).then_some((left, right))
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
