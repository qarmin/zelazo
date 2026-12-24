//! Where a caret stands in text wrapped at a width: the place before each char and after the last one, with the line
//! it is on, from the same line breaking that paints the text.
use std::{ops::Range, sync::Arc};

use parley::{Alignment, AlignmentOptions, Layout, Line};
use zelazo_ir::{TextAlign, TextPlacement, has_right_to_left};
use zelazo_theme::{TextAdvances, Typography};

use crate::{
    TextEngine,
    engine::{SHAPED_AT_ONCE, collected},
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

/// A selected part of a line, from its left to its right edge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SelectedSpan {
    pub line: u32,
    pub left: f32,
    pub right: f32,
}

/// Parts of a selection closer than this are one part: neighbours meet but for the error of adding their advances.
const TOUCHING: f32 = 0.01;

impl SelectedSpan {
    /// Takes `other` in when the two meet on one line.
    fn joined(&mut self, other: Self) -> bool {
        let meet = |a: f32, b: f32| (a - b).abs() < TOUCHING;
        if self.line != other.line {
            return false;
        }
        if meet(self.right, other.left) {
            self.right = other.right;
        } else if meet(self.left, other.right) {
            self.left = other.left;
        } else {
            return false;
        }
        true
    }
}

/// Which char every byte of a text belongs to and, last, how many chars there are.
struct CharIndex(Vec<usize>);

impl CharIndex {
    fn of(text: &str) -> Self {
        let mut index = Vec::with_capacity(text.len() + 1);
        for (at, character) in text.chars().enumerate() {
            index.extend(std::iter::repeat_n(at, character.len_utf8()));
        }
        index.push(index.last().map_or(0, |last| last + 1));
        Self(index)
    }

    fn at(&self, byte: usize) -> usize {
        self.0.get(byte).or(self.0.last()).copied().unwrap_or(0)
    }
}

/// A char of a line: its index in the text and its edges.
struct PlacedChar {
    index: usize,
    left: f32,
    right: f32,
    rtl: bool,
}

impl PlacedChar {
    /// Where a caret before the char stands.
    fn caret(&self) -> f32 {
        if self.rtl { self.right } else { self.left }
    }
}

/// The chars of a line with their edges, and how wide the line is. Chars of one cluster share its advance evenly.
fn placed_chars(steps: Vec<Step>, index: &CharIndex) -> (Vec<PlacedChar>, f32) {
    let mut placed = Vec::with_capacity(steps.len());
    let mut x = 0.0;
    for Step { text, advance, rtl } in steps {
        let first = index.at(text.start);
        let count = index.at(text.end).saturating_sub(first).max(1);
        let edge = |step: usize| {
            let along = advance * step as f32 / count as f32;
            if rtl { x + advance - along } else { x + along }
        };
        placed.extend((0..count).map(|step| {
            let (near, far) = (edge(step), edge(step + 1));
            PlacedChar {
                index: first + step,
                left: near.min(far),
                right: near.max(far),
                rtl,
            }
        }));
        x += advance;
    }
    (placed, x)
}

impl TextEngine {
    /// Where a caret stands before each `char` of `text` set on one line, and after the last one: `chars + 1`
    /// offsets from the left edge, falling where the text runs right to left; the largest is the width of the text.
    /// Chars that shape into one cluster (a letter and its combining mark) share the cluster's advance evenly. Only the
    /// first line counts when the text has line breaks.
    pub fn caret_offsets(&mut self, text: &str, typography: &Typography) -> Arc<[f32]> {
        let style = StyleKey::of(typography);
        if let Some(found) = self.carets.get(&style, text) {
            return found;
        }
        // A view asks where the carets of every line of an editor stand before layout asks for the lines themselves:
        // a short text gives both from this one build.
        let lines_too = text.len() <= SHAPED_AT_ONCE && self.shaped.get(&(style.clone(), None), text).is_none();
        let layout = &mut self.built(text, &style, typography).layout;
        let offsets: Arc<[f32]> = boundaries(only_line(layout, text, typography), text, layout.is_rtl()).into();
        if lines_too {
            let whole = Arc::new(collected(layout, text, typography, None));
            self.shaped.insert((style.clone(), None), text, whole);
        }
        self.carets.insert(style, text, Arc::clone(&offsets));
        offsets
    }

    /// How wide the first line of `text` is up to each of its chars, whichever way they run: `chars + 1` widths.
    pub(crate) fn widths_up_to(&mut self, text: &str, typography: &Typography) -> Arc<[f32]> {
        if !has_right_to_left(text) {
            return self.caret_offsets(text, typography);
        }
        let layout = &mut self.built(text, &StyleKey::of(typography), typography).layout;
        let steps = only_line(layout, text, typography).unwrap_or_default();
        let (placed, _) = placed_chars(steps, &CharIndex::of(text));
        let mut widths = vec![0.0; text.chars().count()];
        for char in placed {
            if let Some(width) = widths.get_mut(char.index) {
                *width = char.right - char.left;
            }
        }
        let up_to = widths.iter().scan(0.0, |sum, width| {
            *sum += width;
            Some(*sum)
        });
        std::iter::once(0.0).chain(up_to).collect()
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
    ) -> Vec<CaretPlace> {
        let layout = self.wrapped(text, typography, width);
        let mut places = places(line_steps(layout, text, typography), text, layout.is_rtl());
        let shift = self.line_shifts(text, typography, width, align);
        for place in &mut places {
            place.x += shift(place.line);
        }
        places
    }

    /// The parts of its lines the `chars` of `text` cover, from left to right on each: one for each direction the text
    /// changes to, as neighbours in the text need not stand side by side there. With `wrapped`, a width and an alignment,
    /// the lines are those of [`Self::wrapped_carets`], else there is the first one.
    pub fn selected_spans(
        &mut self,
        text: &str,
        typography: &Typography,
        chars: &Range<usize>,
        wrapped: Option<(f32, TextAlign)>,
    ) -> Vec<SelectedSpan> {
        let layout: &Layout<()> = if let Some((width, _)) = wrapped {
            self.wrapped(text, typography, width)
        } else {
            let layout = &mut self.built(text, &StyleKey::of(typography), typography).layout;
            layout.set_alignment(Alignment::Start, AlignmentOptions::default());
            layout.break_all_lines(None);
            layout
        };
        let index = CharIndex::of(text);
        let shown = if wrapped.is_some() { usize::MAX } else { 1 };
        let mut spans: Vec<SelectedSpan> = Vec::new();
        for (line, steps) in (0..).zip(line_steps(layout, text, typography).take(shown)) {
            let (placed, _) = placed_chars(steps, &index);
            let selected = placed
                .iter()
                .filter(|char| chars.contains(&char.index) && char.left < char.right);
            for char in selected {
                let span = SelectedSpan {
                    line,
                    left: char.left,
                    right: char.right,
                };
                if !spans.last_mut().is_some_and(|last| last.joined(span)) {
                    spans.push(span);
                }
            }
        }
        if let Some((width, align)) = wrapped {
            let shift = self.line_shifts(text, typography, width, align);
            for span in &mut spans {
                let along = shift(span.line);
                span.left += along;
                span.right += along;
            }
        }
        spans
    }

    /// The layout of `text` broken into lines at `width`, each from the left edge.
    fn wrapped(&mut self, text: &str, typography: &Typography, width: f32) -> &Layout<()> {
        let layout = &mut self.built(text, &StyleKey::of(typography), typography).layout;
        let width = width.max(1.0);
        layout.set_alignment(Alignment::Start, AlignmentOptions::default());
        match typography.advances {
            TextAdvances::Fractional => layout.break_all_lines(Some(width)),
            TextAdvances::Pixel => break_lines(layout, text, typography.letter_spacing, Some(width)),
        }
        layout
    }

    /// How far from the left edge each line of a wrapped text starts.
    fn line_shifts(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        align: TextAlign,
    ) -> impl Fn(u32) -> f32 + use<> {
        let shaped = (align != TextAlign::Start).then(|| {
            let placement = TextPlacement {
                align,
                ..TextPlacement::default()
            };
            self.shape_placed(text, typography, (width, 0.0, None), placement)
        });
        // The line after a last line break has a caret, but no text to be shaped.
        let empty = (width * share(align)).round();
        move |line| {
            shaped.as_ref().map_or(0.0, |shaped| {
                shaped.lines.get(line as usize).map_or(empty, |line| line.x)
            })
        }
    }
}

fn only_line(layout: &mut Layout<()>, text: &str, typography: &Typography) -> Option<Vec<Step>> {
    layout.set_alignment(Alignment::Start, AlignmentOptions::default());
    layout.break_all_lines(None);
    line_steps(layout, text, typography).next()
}

/// `rtl` is the direction of the whole text: a caret behind its last char stands at the end its lines run to.
fn places(lines: impl Iterator<Item = Vec<Step>>, text: &str, rtl: bool) -> Vec<CaretPlace> {
    let index = CharIndex::of(text);
    let chars = index.at(text.len());
    let mut places: Vec<Option<CaretPlace>> = vec![None; chars + 1];
    let mut end = CaretPlace::default();
    let mut last_width = 0.0;
    for (line, steps) in (0..).zip(lines) {
        let (placed, width) = placed_chars(steps, &index);
        for char in placed {
            if let Some(slot) = places.get_mut(char.index)
                && slot.is_none()
            {
                *slot = Some(CaretPlace { x: char.caret(), line });
            }
        }
        last_width = width;
        end = CaretPlace {
            x: if rtl { 0.0 } else { width },
            line,
        };
    }
    // After a final line break the caret starts a line of its own, whether or not the layout made one.
    if text.ends_with('\n') && last_width > 0.0 {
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

/// Where a caret stands before each char of `first_line` and after its last one; `rtl` as for `places`.
fn boundaries(first_line: Option<Vec<Step>>, text: &str, rtl: bool) -> Vec<f32> {
    let index = CharIndex::of(text);
    let chars = index.at(text.len());
    let mut offsets = vec![f32::NAN; chars + 1];
    let (placed, width) = placed_chars(first_line.unwrap_or_default(), &index);
    for char in placed {
        if let Some(slot) = offsets.get_mut(char.index) {
            *slot = char.caret();
        }
    }
    // Chars no cluster covers (a line break and what follows it) stand where the text before them ends.
    let mut last = 0.0;
    for (index, slot) in offsets.iter_mut().enumerate() {
        if slot.is_nan() {
            *slot = match index == chars {
                true if rtl => 0.0,
                true => width,
                false => last,
            };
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
