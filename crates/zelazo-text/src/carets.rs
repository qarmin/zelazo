//! Where a caret stands in text wrapped at a width: the place before each char and after the last one, with the line
//! it is on, from the same line breaking that paints the text.
use std::ops::Range;

use parley::{Alignment, AlignmentOptions, Layout, Line};
use zelazo_ir::{TextAlign, TextPlacement};
use zelazo_theme::{TextAdvances, Typography};

use crate::{
    TextEngine,
    pixel::{break_lines, pixel_line},
    style::StyleKey,
};

/// A grapheme cluster of a line, in visual order, with its advance.
pub(crate) struct Step {
    pub text: Range<usize>,
    pub advance: f32,
    pub rtl: bool,
}

/// The clusters of every line of `layout`, with the advances `typography` sets them at.
pub(crate) fn line_steps<'a>(
    layout: &'a Layout<()>,
    text: &'a str,
    typography: &'a Typography,
) -> impl Iterator<Item = Vec<Step>> + 'a {
    layout
        .lines()
        .enumerate()
        .map(move |(index, line)| match typography.advances {
            TextAdvances::Fractional => fractional_steps(&line),
            TextAdvances::Pixel => pixel_line(&line, index, text, typography.letter_spacing).steps,
        })
}

fn fractional_steps(line: &Line<'_, ()>) -> Vec<Step> {
    line.runs()
        .flat_map(|run| {
            run.visual_clusters().map(|cluster| Step {
                text: cluster.text_range(),
                advance: cluster.advance(),
                rtl: cluster.is_rtl(),
            })
        })
        .collect()
}

/// How much of the free room is before the text.
pub(crate) fn share(align: TextAlign) -> f32 {
    match align {
        TextAlign::Start => 0.0,
        TextAlign::Center => 0.5,
        TextAlign::End => 1.0,
    }
}

/// A place between two chars of wrapped text: across from the left edge of its line, and the line (0 is the first).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CaretPlace {
    pub x: f32,
    pub line: u32,
}

impl TextEngine {
    /// `chars + 1` places of `text` wrapped at `width` (hard line breaks start a line too). Chars that shape into
    /// one cluster share its advance evenly, as in [`TextEngine::caret_offsets`]. The lines are aligned in the width as
    /// `shape_placed` aligns them.
    pub fn wrapped_carets(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        align: TextAlign,
    ) -> Vec<CaretPlace> {
        let mut places = self.unaligned_carets(text, typography, width);
        if align == TextAlign::Start {
            return places;
        }
        let placement = TextPlacement {
            align,
            ..TextPlacement::default()
        };
        let shaped = self.shape_placed(text, typography, (width, 0.0, None), placement);
        // The line after a last line break has a caret, but no text to be shaped.
        let empty = (width * share(align)).round();
        for place in &mut places {
            place.x += shaped.lines.get(place.line as usize).map_or(empty, |line| line.x);
        }
        places
    }

    fn unaligned_carets(&mut self, text: &str, typography: &Typography, width: f32) -> Vec<CaretPlace> {
        let style = StyleKey::of(typography);
        let layout = &mut self.built(text, &style, typography).layout;
        let width = width.max(1.0);
        layout.set_alignment(Alignment::Start, AlignmentOptions::default());
        match typography.advances {
            TextAdvances::Fractional => layout.break_all_lines(Some(width)),
            TextAdvances::Pixel => break_lines(layout, text, typography.letter_spacing, Some(width)),
        }
        places(line_steps(layout, text, typography), text)
    }
}

fn places(lines: impl Iterator<Item = Vec<Step>>, text: &str) -> Vec<CaretPlace> {
    let chars = text.chars().count();
    let mut places: Vec<Option<CaretPlace>> = vec![None; chars + 1];
    let mut end = CaretPlace::default();
    for (index, steps) in lines.enumerate() {
        let line_number = u32::try_from(index).unwrap_or(u32::MAX);
        let mut x = 0.0;
        for Step {
            text: range,
            advance,
            rtl,
        } in steps
        {
            let first = text.get(..range.start).map_or(chars, |before| before.chars().count());
            let count = text.get(range).map_or(1, |part| part.chars().count()).max(1);
            for step in 0..count {
                let along = advance * step as f32 / count as f32;
                let at = if rtl { x + advance - along } else { x + along };
                if let Some(slot) = places.get_mut(first + step)
                    && slot.is_none()
                {
                    *slot = Some(CaretPlace {
                        x: at,
                        line: line_number,
                    });
                }
            }
            x += advance;
        }
        end = CaretPlace { x, line: line_number };
    }
    // After a final line break the caret starts a line of its own, whether or not the layout made one.
    if text.ends_with('\n') && end.x > 0.0 {
        end = CaretPlace {
            x: 0.0,
            line: end.line + 1,
        };
    }
    let mut last = CaretPlace::default();
    places
        .into_iter()
        .enumerate()
        .map(|(index, place)| {
            let place = match place {
                Some(place) => place,
                None if index == chars => end,
                // A line break no cluster covers stands where the text before it ends.
                None => last,
            };
            last = place;
            place
        })
        .collect()
}

/// Where a caret stands before each char of `first_line` and after its last one.
pub(crate) fn boundaries(first_line: Option<Vec<Step>>, text: &str) -> Vec<f32> {
    let chars = text.chars().count();
    let mut offsets = vec![f32::NAN; chars + 1];
    let mut x = 0.0;
    for Step {
        text: range,
        advance,
        rtl,
    } in first_line.unwrap_or_default()
    {
        let first = text.get(..range.start).map_or(chars, |before| before.chars().count());
        let count = text.get(range).map_or(1, |part| part.chars().count()).max(1);
        for step in 0..count {
            let along = advance * step as f32 / count as f32;
            if let Some(slot) = offsets.get_mut(first + step) {
                *slot = if rtl { x + advance - along } else { x + along };
            }
        }
        x += advance;
    }
    // Chars no cluster covers (a line break and what follows it) stand where the text before them ends.
    let mut last = 0.0;
    for (index, slot) in offsets.iter_mut().enumerate() {
        if slot.is_nan() {
            *slot = if index == chars { x } else { last };
        }
        last = *slot;
    }
    offsets
}

#[cfg(test)]
mod tests {
    use zelazo_ir::Token;
    use zelazo_theme::Theme;

    use super::*;

    fn body() -> Typography {
        Theme::dark()
            .typography(&Token::from("type.body"))
            .expect("the body type")
    }

    #[test]
    fn a_wrapped_text_starts_its_second_line_at_the_left_edge() {
        let mut engine = TextEngine::new();
        let typography = body();
        let one_line = engine.caret_offsets("hello world", &typography);
        let width = one_line[6] + 2.0;
        let places = engine.wrapped_carets("hello world", &typography, width, TextAlign::Start);
        assert_eq!(places.len(), 12);
        assert_eq!(places[0], CaretPlace { x: 0.0, line: 0 });
        assert_eq!(places[6], CaretPlace { x: 0.0, line: 1 }, "before the w");
        assert!((places[11].x - (one_line[11] - one_line[6])).abs() < 0.5);
        assert_eq!(places[11].line, 1);
        let wide = engine.wrapped_carets("hello world", &typography, 1000.0, TextAlign::Start);
        assert!(wide.iter().all(|place| place.line == 0));
    }

    #[test]
    fn a_line_break_starts_a_line_and_a_final_one_puts_the_caret_below() {
        let mut engine = TextEngine::new();
        let typography = body();
        let places = engine.wrapped_carets("ab\ncd\n", &typography, 1000.0, TextAlign::Start);
        assert_eq!(places.len(), 7);
        assert_eq!(places[3], CaretPlace { x: 0.0, line: 1 }, "before the c");
        assert_eq!(places[2].line, 0, "before the break");
        assert_eq!(places[6], CaretPlace { x: 0.0, line: 2 });
        assert_eq!(
            engine.wrapped_carets("", &typography, 100.0, TextAlign::Start),
            [CaretPlace::default()]
        );
    }

    #[test]
    fn carets_of_aligned_lines_stand_where_the_lines_are_painted() {
        let (mut engine, typography) = (TextEngine::new(), body());
        let text = "one two\nx\n";
        let start = engine.wrapped_carets(text, &typography, 200.0, TextAlign::Start);
        for (align, share) in [(TextAlign::Center, 0.5), (TextAlign::End, 1.0)] {
            let placement = TextPlacement {
                align,
                ..TextPlacement::default()
            };
            let painted = engine.shape_placed(text, &typography, (200.0, 0.0, None), placement);
            let places = engine.wrapped_carets(text, &typography, 200.0, align);
            for (place, unaligned) in places.iter().zip(&start) {
                let shift = painted
                    .lines
                    .get(place.line as usize)
                    .map_or(200.0 * share, |line| line.x);
                assert!((place.x - unaligned.x - shift).abs() < 0.01, "{align:?} {place:?}");
            }
            assert_eq!(
                places.last().map(|place| (place.x, place.line)),
                Some((200.0 * share, 2))
            );
        }
    }
}
