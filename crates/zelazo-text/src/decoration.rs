use std::{ops::Range, sync::Arc};

use skrifa::{
    FontRef,
    instance::{LocationRef, NormalizedCoord, Size},
    metrics::{Decoration, Metrics},
};
use zelazo_ir::{TextAlign, TextDecoration, TextOverflow, TextPlacement, WritingDirection};
use zelazo_theme::Typography;

use crate::{
    TextEngine,
    shaped::{GlyphRun, ShapedText},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecorationLine {
    Underline,
    LineThrough,
    /// A box behind the letters of a part of the text, a little wider than they are.
    Fill,
}

impl DecorationLine {
    /// CSS paints an underline before the glyphs and a line-through after them.
    pub fn under_glyphs(self) -> bool {
        self != Self::LineThrough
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
            push(
                DecorationLine::LineThrough,
                (left, right),
                font.through(baseline, thickness),
            );
        }
    }
    bars
}

/// Room beside the letters in a box behind them, as a part of the font size.
const FILL_ROOM: f32 = 1.0 / 7.0;

/// The bars `line` draws over the bytes `part` of `shaped` set at `origin`: one for each piece of a line whose glyphs
/// stand side by side, on whole pixels, placed by the font the piece starts with.
pub fn part_bars(
    shaped: &ShapedText,
    (x, y): (f32, f32),
    part: &Range<u32>,
    line: DecorationLine,
) -> Vec<DecorationBar> {
    let mut bars = Vec::new();
    for piece in pieces(shaped, part) {
        let font = FontLines::of(piece.run);
        let baseline = (y + piece.baseline).round();
        let (left, right) = ((x + piece.left).round(), (x + piece.right).round());
        let thickness = font.thickness.round().max(1.0);
        let (room, top, height) = match line {
            DecorationLine::Underline => (0.0, baseline + font.underline_below.round(), thickness),
            DecorationLine::LineThrough => (0.0, font.through(baseline, thickness), thickness),
            DecorationLine::Fill => {
                let (above, below) = (font.ascent.round(), font.descent.round());
                let room = (piece.run.font_size * FILL_ROOM).round();
                (room, baseline - above, above + below)
            }
        };
        bars.push(DecorationBar {
            line,
            x: left - room,
            y: top,
            width: right - left + 2.0 * room,
            height,
        });
    }
    bars
}

/// A box of a part of a text: which part, and its left, top, right and bottom edge.
pub type PartBox = (usize, [f32; 4]);

impl TextEngine {
    /// `text` as a text node `width` wide paints it with `TextOverflow::BreakWords`.
    fn shape_broken(
        &mut self,
        text: &str,
        typography: &Typography,
        (width, align, direction): (f32, TextAlign, WritingDirection),
    ) -> Arc<ShapedText> {
        let placement = TextPlacement {
            align,
            overflow: TextOverflow::BreakWords,
            direction: Some(direction),
            ..TextPlacement::default()
        };
        self.shape_placed(text, typography, (width, 0.0, None), placement)
    }

    /// How far below the top of such a text each of its lines starts.
    pub fn line_tops(
        &mut self,
        text: &str,
        typography: &Typography,
        placed: (f32, TextAlign, WritingDirection),
    ) -> Vec<f32> {
        tops(&self.shape_broken(text, typography, placed))
    }

    /// Where `parts` of `text` stand when a text node `width` wide paints it with `TextOverflow::BreakWords`: a box as high
    /// as its line for each piece of a line that a part covers.
    pub fn part_boxes(
        &mut self,
        text: &str,
        typography: &Typography,
        parts: &[Range<u32>],
        (width, align, direction): (f32, TextAlign, WritingDirection),
    ) -> Vec<PartBox> {
        let shaped = self.shape_broken(text, typography, (width, align, direction));
        let tops = tops(&shaped);
        let mut boxes = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            boxes.extend(pieces(&shaped, part).into_iter().map(|piece| {
                let top = tops.get(piece.line).copied().unwrap_or(0.0);
                let height = shaped.lines.get(piece.line).map_or(0.0, |line| line.line_height);
                (index, [piece.left, top, piece.right, top + height])
            }));
        }
        boxes
    }
}

fn tops(shaped: &ShapedText) -> Vec<f32> {
    let heights = shaped.lines.iter().map(|line| line.line_height);
    heights
        .scan(0.0, |next, height| Some(std::mem::replace(next, *next + height)))
        .collect()
}

/// Where the glyphs of a part of a text stand side by side on one line, in pixels of the text's box.
struct Piece<'a> {
    line: usize,
    left: f32,
    right: f32,
    baseline: f32,
    run: &'a GlyphRun,
}

/// The pieces of the bytes `part` of `shaped`, line by line and from left to right.
fn pieces<'a>(shaped: &'a ShapedText, part: &Range<u32>) -> Vec<Piece<'a>> {
    let mut pieces: Vec<Piece<'a>> = Vec::new();
    let bytes = part.start as usize..part.end as usize;
    let lines = shaped.lines.iter().enumerate();
    for (index, line) in lines.filter(|(_, line)| line.text.start < bytes.end && bytes.start < line.text.end) {
        let first = shaped.runs.partition_point(|run| run.line < index);
        let runs = shaped.runs.get(first..).unwrap_or_default().iter();
        let mut glyphs: Vec<(f32, u32, &GlyphRun)> = runs
            .take_while(|run| run.line == index)
            .flat_map(|run| run.glyphs.iter().map(move |glyph| (glyph.x, glyph.text, run)))
            .collect();
        glyphs.sort_by(|one, other| one.0.total_cmp(&other.0));
        // Whitespace that hangs past the end of the line is no part of it.
        let end = line.x + line.width;
        let mut open: Option<Piece<'a>> = None;
        for (x, text, run) in glyphs {
            if part.contains(&text) && x < end {
                open.get_or_insert(Piece {
                    line: index,
                    left: x.max(line.x),
                    right: end,
                    baseline: line.baseline,
                    run,
                });
            } else if let Some(piece) = open.take() {
                pieces.push(Piece {
                    right: x.min(end),
                    ..piece
                });
            }
        }
        pieces.extend(open);
    }
    pieces.retain(|piece| piece.right > piece.left);
    pieces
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
    descent: f32,
    /// From the baseline down to the top of the underline.
    underline_below: f32,
    thickness: f32,
}

impl FontLines {
    /// The top of a line through letters that stand on `baseline`.
    fn through(&self, baseline: f32, thickness: f32) -> f32 {
        (baseline - self.ascent.round() + 2.0 * self.ascent / 3.0 - thickness / 2.0).round()
    }

    /// The run's font at its size, or a guess from the size where the font has no underline.
    fn of(run: &GlyphRun) -> Self {
        let size = run.font_size;
        let guess = Self {
            ascent: size * 0.9,
            descent: size * 0.25,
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
            descent: -metrics.descent,
            underline_below: -underline.offset,
            thickness: underline.thickness,
        }
    }
}
