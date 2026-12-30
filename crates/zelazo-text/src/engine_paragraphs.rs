//! A text of several paragraphs is set one paragraph at a time and put together, so a letter typed into a long note
//! shapes the paragraph it stands in while the others come out of the caches.

use std::sync::Arc;

use zelazo_ir::{TextAlign, WritingDirection};
use zelazo_theme::Typography;

use super::TextEngine;
use crate::{
    base::Base,
    carets::CaretPlace,
    shaped::{ContentWidths, GlyphInk, GlyphRun, InkExtent, PositionedGlyph, ShapedLine, ShapedText},
    style::StyleKey,
};

const PARAGRAPH_END: char = '\n';
/// What Windows puts before the end of a paragraph; anywhere else it is a line break of its own.
const BEFORE_END: char = '\r';

/// Whether `text` is set one paragraph at a time: a text with parts of other faces is not, as the heights of its lines
/// are not all the same.
pub(crate) fn splits_in(text: &str, typography: &Typography) -> bool {
    typography.parts.is_empty() && splits(text)
}

/// Whether every paragraph of `text` can be set alone, on the base of the whole, and come out as in it: one with other
/// line breaks stays in one piece. Only digits in a paragraph of their own differ, below an Arabic one in a style with
/// letter spacing: alone they get it.
fn splits(text: &str) -> bool {
    text.contains(PARAGRAPH_END) && (is_plain(text) || has_only_these_ends(text))
}

/// ASCII with no line break but `\n`: every byte is looked at without stopping, which the compiler turns into SIMD.
fn is_plain(text: &str) -> bool {
    let odd = |byte: u8| !byte.is_ascii() | matches!(byte, b'\r' | b'\x0b' | b'\x0c');
    !text.bytes().fold(false, |found, byte| found | odd(byte))
}

fn has_only_these_ends(text: &str) -> bool {
    !text.contains(['\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'])
        && (text.split(BEFORE_END).skip(1)).all(|after| after.starts_with(PARAGRAPH_END))
}

/// The paragraphs of a text that [`splits`], without the characters that end them, and how many those are.
pub(crate) fn paragraphs(text: &str) -> impl Iterator<Item = (&str, usize)> {
    text.split_inclusive(PARAGRAPH_END)
        .chain(text.ends_with(PARAGRAPH_END).then_some(""))
        .map(|paragraph| {
            let bare = paragraph.trim_end_matches([BEFORE_END, PARAGRAPH_END]);
            (bare, paragraph.len() - bare.len())
        })
}

/// Where the top of a line stands: parley sums the heights of the lines above it in f64 and rounds the sum.
fn top_of(line: usize, line_height: f32) -> f32 {
    (line as f64 * f64::from(line_height)).round() as f32
}

/// The paragraphs set so far, one under the other.
struct Joined {
    width: f32,
    lines: Vec<ShapedLine>,
    runs: Vec<GlyphRun>,
    ink: Ink,
}

/// What the paragraphs' glyphs cover together.
#[derive(Clone, Copy)]
enum Ink {
    Known(Option<InkExtent>),
    /// The lines of a paragraph did not all move down by the same, so its box is not the old one moved.
    ToMeasure,
}

impl Joined {
    fn new() -> Self {
        Self {
            width: 0.0,
            lines: Vec::new(),
            runs: Vec::new(),
            ink: Ink::Known(None),
        }
    }

    /// Adds the paragraph that starts at the byte `start` of the whole text and whose glyphs cover `ink`.
    fn add(&mut self, paragraph: &ShapedText, ink: Option<InkExtent>, start: usize) {
        let above = self.lines.len();
        let down = |line: usize| {
            paragraph.lines.get(line).map_or(0.0, |shaped| {
                top_of(above + line, shaped.line_height) - top_of(line, shaped.line_height)
            })
        };
        self.width = self.width.max(paragraph.width);
        let first_down = down(0);
        self.ink = match self.ink {
            Ink::Known(known)
                if (1..paragraph.lines.len()).all(|line| down(line).to_bits() == first_down.to_bits()) =>
            {
                Ink::Known(InkExtent::both(known, ink.map(|ink| ink.moved_down(first_down))))
            }
            _ => Ink::ToMeasure,
        };
        self.lines
            .extend(paragraph.lines.iter().enumerate().map(|(index, line)| ShapedLine {
                baseline: line.baseline + down(index),
                text: start + line.text.start..start + line.text.end,
                ..*line
            }));
        let first_byte = u32::try_from(start).unwrap_or(u32::MAX);
        self.runs.extend(paragraph.runs.iter().map(|run| {
            let down = down(run.line);
            GlyphRun {
                face: run.face.clone(),
                font_size: run.font_size,
                line: above + run.line,
                glyphs: (run.glyphs.iter())
                    .map(|glyph| PositionedGlyph {
                        y: glyph.y + down,
                        text: glyph.text.saturating_add(first_byte),
                        ..*glyph
                    })
                    .collect(),
            }
        }));
    }

    fn end_line(&mut self, end: usize) {
        if let Some(line) = self.lines.last_mut() {
            line.text.end += end;
        }
    }

    fn finish(self) -> ShapedText {
        let height: f64 = self.lines.iter().map(|line| f64::from(line.line_height)).sum();
        ShapedText {
            width: self.width,
            height: height as f32,
            lines: self.lines,
            runs: self.runs,
            hidden: 0..0,
            glyph_ink: match self.ink {
                Ink::Known(ink) => GlyphInk::known(ink),
                Ink::ToMeasure => GlyphInk::default(),
            },
        }
    }
}

/// `text`, which [`splits`], out of its paragraphs as `shape` sets each.
pub(super) fn joined(
    engine: &mut TextEngine,
    text: &str,
    mut shape: impl FnMut(&mut TextEngine, &str) -> Arc<ShapedText>,
) -> ShapedText {
    let mut joined = Joined::new();
    let mut start = 0;
    for (paragraph, end) in paragraphs(text) {
        let shaped = shape(engine, paragraph);
        let ink = engine.extent(&shaped);
        joined.add(&shaped, ink, start);
        joined.end_line(end);
        start += paragraph.len() + end;
    }
    joined.finish()
}

impl TextEngine {
    /// `text` wrapped at `max_width` out of its paragraphs; `None` when it has only one or has to be set whole.
    pub(super) fn shape_paragraphs(
        &mut self,
        text: &str,
        typography: &Typography,
        max_width: Option<f32>,
        base: Base,
    ) -> Option<Arc<ShapedText>> {
        if !splits_in(text, typography) {
            return None;
        }
        let base = base.of_paragraphs(text);
        Some(Arc::new(joined(self, text, |engine, paragraph| {
            engine.shape_on(paragraph, typography, max_width, base)
        })))
    }

    pub(super) fn widths_of_paragraphs(
        &mut self,
        text: &str,
        typography: &Typography,
        base: Base,
    ) -> Option<ContentWidths> {
        splits_in(text, typography).then(|| {
            let base = base.of_paragraphs(text);
            let none = ContentWidths { min: 0.0, max: 0.0 };
            paragraphs(text).fold(none, |widest, (paragraph, _)| {
                let widths = self.content_widths_on(paragraph, typography, base);
                ContentWidths {
                    min: widest.min.max(widths.min),
                    max: widest.max.max(widths.max),
                }
            })
        })
    }

    /// `chars + 1` places of `text` wrapped at `width` (hard line breaks start a line too). Chars that shape into
    /// one cluster share its advance evenly, as in [`TextEngine::caret_offsets`]. A word wider than `width` breaks, as
    /// `TextOverflow::BreakWords` paints it. The lines are aligned in the width as
    /// `shape_placed` aligns them.
    pub fn wrapped_carets(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        align: TextAlign,
        direction: WritingDirection,
    ) -> Arc<[CaretPlace]> {
        self.carets_on(text, typography, width, (align, direction, Base::in_area(direction)))
    }

    /// `wrapped_carets` of `text` set on `base`.
    fn carets_on(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        placed @ (align, direction, base): (TextAlign, WritingDirection, Base),
    ) -> Arc<[CaretPlace]> {
        let base = base.needed_by(text);
        let style = (StyleKey::of(typography), width.to_bits(), align, direction, base);
        if let Some(found) = self.places.get(&style, text) {
            return found;
        }
        let places: Arc<[CaretPlace]> = if splits_in(text, typography) {
            let base = base.of_paragraphs(text);
            let mut places = Vec::with_capacity(text.len() + 1);
            let mut above = 0;
            for (paragraph, end) in paragraphs(text) {
                let own = self.carets_on(paragraph, typography, width, (align, direction, base));
                let moved = |place: &CaretPlace| CaretPlace {
                    line: above + place.line,
                    ..*place
                };
                places.extend(own.iter().map(moved));
                if let Some(last) = own.last() {
                    // Between the two characters of a line end the caret stands where it does before them.
                    places.extend(std::iter::repeat_n(moved(last), end.saturating_sub(1)));
                    above += last.line;
                }
                above += 1;
            }
            places.into()
        } else {
            self.places_of_whole(text, typography, width, placed).into()
        };
        self.places.insert(style, text, Arc::clone(&places));
        places
    }
}

#[cfg(test)]
#[path = "engine_paragraphs_tests.rs"]
mod tests;
