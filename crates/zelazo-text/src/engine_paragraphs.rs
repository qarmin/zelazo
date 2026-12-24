//! A text of several paragraphs is set one paragraph at a time and put together, so a letter typed into a long note
//! shapes the paragraph it stands in while the others come out of the caches.

use std::sync::Arc;

use zelazo_ir::{TextAlign, WritingDirection, has_right_to_left};
use zelazo_theme::Typography;

use super::TextEngine;
use crate::{
    carets::CaretPlace,
    shaped::{ContentWidths, GlyphInk, GlyphRun, InkExtent, PositionedGlyph, ShapedLine, ShapedText},
    style::StyleKey,
};

const PARAGRAPH_END: char = '\n';

/// Whether every paragraph of `text` can be set alone and come out as in the whole. The direction of a whole text
/// follows its first letter, so one with letters from the right stays in one piece, as does one with other line breaks.
fn splits(text: &str) -> bool {
    text.contains(PARAGRAPH_END)
        && !text.contains(['\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'])
        && !has_right_to_left(text)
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

    fn end_line(&mut self) {
        if let Some(line) = self.lines.last_mut() {
            line.text.end += PARAGRAPH_END.len_utf8();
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

impl TextEngine {
    /// `text` wrapped at `max_width` out of its paragraphs; `None` when it has only one or has to be set whole.
    pub(super) fn shape_paragraphs(
        &mut self,
        text: &str,
        typography: &Typography,
        max_width: Option<f32>,
    ) -> Option<Arc<ShapedText>> {
        if !splits(text) {
            return None;
        }
        let mut joined = Joined::new();
        let mut start = 0;
        for paragraph in text.split(PARAGRAPH_END) {
            if start > 0 {
                joined.end_line();
            }
            let shaped = self.shape(paragraph, typography, max_width);
            let ink = self.extent(&shaped);
            joined.add(&shaped, ink, start);
            start += paragraph.len() + PARAGRAPH_END.len_utf8();
        }
        Some(Arc::new(joined.finish()))
    }

    pub(super) fn widths_of_paragraphs(&mut self, text: &str, typography: &Typography) -> Option<ContentWidths> {
        splits(text).then(|| {
            let none = ContentWidths { min: 0.0, max: 0.0 };
            text.split(PARAGRAPH_END).fold(none, |widest, paragraph| {
                let widths = self.content_widths(paragraph, typography);
                ContentWidths {
                    min: widest.min.max(widths.min),
                    max: widest.max.max(widths.max),
                }
            })
        })
    }

    /// `chars + 1` places of `text` wrapped at `width` (hard line breaks start a line too). Chars that shape into
    /// one cluster share its advance evenly, as in [`TextEngine::caret_offsets`]. The lines are aligned in the width as
    /// `shape_placed` aligns them.
    pub fn wrapped_carets(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        align: TextAlign,
        direction: WritingDirection,
    ) -> Arc<[CaretPlace]> {
        let style = (StyleKey::of(typography), width.to_bits(), align, direction);
        if let Some(found) = self.places.get(&style, text) {
            return found;
        }
        let places: Arc<[CaretPlace]> = if direction == WritingDirection::Ltr && splits(text) {
            let mut places = Vec::with_capacity(text.len() + 1);
            let mut above = 0;
            for paragraph in text.split(PARAGRAPH_END) {
                let own = self.wrapped_carets(paragraph, typography, width, align, direction);
                places.extend(own.iter().map(|place| CaretPlace {
                    line: above + place.line,
                    ..*place
                }));
                above += own.last().map_or(0, |end| end.line) + 1;
            }
            places.into()
        } else {
            self.places_of_whole(text, typography, width, align, direction).into()
        };
        self.places.insert(style, text, Arc::clone(&places));
        places
    }
}

#[cfg(test)]
#[path = "engine_paragraphs_tests.rs"]
mod tests;
