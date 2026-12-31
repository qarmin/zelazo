//! Where a caret stands in text wrapped at a width: the place before each char and after the last one, with the line
//! it is on, from the same line breaking that paints the text.
use std::{borrow::Cow, ops::Range, sync::Arc};

use parley::{Alignment, AlignmentOptions, Layout, Line};
use zelazo_ir::{TextAlign, WritingDirection, has_right_to_left};
use zelazo_theme::{TextAdvances, Typography};

use crate::{
    TextEngine,
    base::Base,
    engine::{SHAPED_AT_ONCE, collected, paragraphs, snapped_room, splits_in},
    pixel::{Spacing, break_lines, pixel_line},
    shaped::ShapedLine,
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
        .map(move |(index, line)| match Spacing::of(typography) {
            None => fractional_steps(&line),
            Some(spacing) => pixel_line(&line, index, text, spacing).steps,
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
    /// offsets from the left edge, falling where the text runs right to left; the largest is the width of a text that
    /// runs one way. Chars that shape into one cluster (a letter and its combining mark) share the cluster's advance evenly. Only the
    /// first line counts when the text has line breaks. `direction` is that of the area the text is painted in.
    pub fn caret_offsets(&mut self, text: &str, typography: &Typography, direction: WritingDirection) -> Arc<[f32]> {
        let key = (StyleKey::of(typography), direction);
        if let Some(found) = self.carets.get(&key, text) {
            return found;
        }
        let typography = &*painted(typography, direction);
        let style = StyleKey::of(typography);
        // A view asks where the carets of every line of an editor stand before layout asks for the lines themselves:
        // a short text gives both from this one build.
        let lines_too = direction == WritingDirection::Ltr
            && text.len() <= SHAPED_AT_ONCE
            && self.shaped.get(&(style.clone(), None), text).is_none();
        let layout = &mut self.built_on(text, &style, typography, Base::in_area(direction)).layout;
        let offsets: Arc<[f32]> = boundaries(only_line(layout, text, typography), text, layout.is_rtl()).into();
        if lines_too {
            let whole = Arc::new(collected(layout, text, typography, None));
            self.shaped.insert((style, None), text, whole);
        }
        self.carets.insert(key, text, Arc::clone(&offsets));
        offsets
    }

    /// How wide the first line of `text`, set on `base`, is up to each of its chars, whichever way they run:
    /// `chars + 1` widths.
    pub(crate) fn widths_up_to(&mut self, text: &str, typography: &Typography, base: Base) -> Arc<[f32]> {
        if base == Base::Own && !has_right_to_left(text) {
            return self.caret_offsets(text, typography, WritingDirection::Ltr);
        }
        let layout = &mut self.built_on(text, &StyleKey::of(typography), typography, base).layout;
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

    /// [`Self::wrapped_carets`] of a text set in one piece on a base, worked out anew.
    pub(crate) fn places_of_whole(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        (align, direction, base): (TextAlign, WritingDirection, Base),
    ) -> Vec<CaretPlace> {
        let shift = self.line_shifts(text, typography, width, (align, direction, base));
        let width = room(typography, width, direction);
        let typography = &*painted(typography, direction);
        let layout = self.wrapped(text, typography, width, base);
        let mut places = places(line_steps(layout, text, typography), text, layout.is_rtl());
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
        direction: WritingDirection,
    ) -> Vec<SelectedSpan> {
        let base = Base::in_area(direction);
        if !splits_in(text, typography) {
            return self.spans_of_whole(text, typography, chars, wrapped, (direction, base));
        }
        let base = base.of_paragraphs(text);
        let mut spans = Vec::new();
        let (mut first, mut above) = (0, 0);
        for (paragraph, end) in paragraphs(text) {
            let count = paragraph.chars().count();
            let within = chars.start.max(first)..chars.end.min(first + count);
            if !within.is_empty() {
                let within = within.start - first..within.end - first;
                let own = self.spans_of_whole(paragraph, typography, &within, wrapped, (direction, base));
                spans.extend(own.into_iter().map(|span| SelectedSpan {
                    line: above + span.line,
                    ..span
                }));
            }
            first += count + end;
            let Some((width, _)) = wrapped else {
                break;
            };
            if first >= chars.end {
                break;
            }
            let room = room(typography, width, direction).max(1.0);
            let shaped = self.shape_breaking(paragraph, &painted(typography, direction), room, base);
            above += u32::try_from(shaped.lines.len()).unwrap_or(u32::MAX);
        }
        spans
    }

    /// [`Self::selected_spans`] of a text set in one piece on a base.
    pub(crate) fn spans_of_whole(
        &mut self,
        text: &str,
        typography: &Typography,
        chars: &Range<usize>,
        wrapped: Option<(f32, TextAlign)>,
        (direction, base): (WritingDirection, Base),
    ) -> Vec<SelectedSpan> {
        let shift = wrapped.map(|(width, align)| self.line_shifts(text, typography, width, (align, direction, base)));
        let wrap = wrapped.map(|(width, _)| room(typography, width, direction));
        let typography = &*painted(typography, direction);
        let layout: &Layout<()> = if let Some(width) = wrap {
            self.wrapped(text, typography, width, base)
        } else {
            let style = StyleKey::of(typography);
            let layout = &mut self.built_on(text, &style, typography, base).layout;
            layout.set_alignment(Alignment::Left, AlignmentOptions::default());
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
        if let Some(shift) = shift {
            for span in &mut spans {
                let along = shift(span.line);
                span.left += along;
                span.right += along;
            }
        }
        spans
    }

    /// The layout of `text` broken into lines, and words that are wider, at `width`, each from the left edge.
    fn wrapped(&mut self, text: &str, typography: &Typography, width: f32, base: Base) -> &Layout<()> {
        let style = StyleKey::of(typography);
        let width = width.max(1.0);
        let words = self.words_at(text, typography, width, base);
        let layout = &mut self.built_with(text, &style, typography, (base, words)).layout;
        layout.set_alignment(Alignment::Left, AlignmentOptions::default());
        match Spacing::of(typography) {
            None => layout.break_all_lines(Some(width)),
            Some(spacing) => break_lines(layout, text, spacing, Some(width), words),
        }
        layout
    }

    /// How far from the left edge each line of a wrapped text starts.
    fn line_shifts(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        (align, direction, base): (TextAlign, WritingDirection, Base),
    ) -> impl Fn(u32) -> f32 + use<> {
        let from_right = direction == WritingDirection::Rtl;
        // Right-to-left lines let the space they were broken at hang out at the left.
        let share = if from_right { 1.0 - share(align) } else { share(align) };
        let moved = base != Base::Own || align != TextAlign::Start || has_right_to_left(text);
        let starts: Option<Vec<f32>> = moved.then(|| {
            let room = width + snapped_room(typography);
            let shaped = self.shape_breaking(text, &painted(typography, direction), room, base);
            let start = |line: &ShapedLine| line.x + ((width - line.width) * share).round();
            shaped.lines.iter().map(start).collect()
        });
        // The line after a last line break has a caret, but no text to be shaped.
        let empty = (width * share).round();
        move |line| {
            starts
                .as_ref()
                .map_or(0.0, |starts| starts.get(line as usize).copied().unwrap_or(empty))
        }
    }
}

/// The typography a text is set with in an area of `direction`: `shape_rtl` never snaps advances to pixels.
pub(crate) fn painted(typography: &Typography, direction: WritingDirection) -> Cow<'_, Typography> {
    if direction == WritingDirection::Rtl && !typography.advances.is_fractional() {
        Cow::Owned(Typography {
            advances: TextAdvances::Fractional,
            ..typography.clone()
        })
    } else {
        Cow::Borrowed(typography)
    }
}

/// The width `shape_placed` breaks the lines of a text from the right at.
fn room(typography: &Typography, width: f32, direction: WritingDirection) -> f32 {
    if direction == WritingDirection::Rtl && !typography.advances.is_fractional() {
        width + snapped_room(typography)
    } else {
        width
    }
}

/// Where a caret behind the last char of a line stands. In a text with letters of both directions, or only from the
/// right, that is the end its lines run to; Latin letters or a number alone in a right-to-left area grow at their own
/// end.
fn behind_last(placed: &[PlacedChar], width: f32, rtl: bool, turning: bool) -> f32 {
    if !rtl {
        return width;
    }
    match placed.iter().max_by_key(|char| char.index) {
        Some(last) if !turning && !last.rtl => last.right,
        _ => 0.0,
    }
}

fn only_line(layout: &mut Layout<()>, text: &str, typography: &Typography) -> Option<Vec<Step>> {
    layout.set_alignment(Alignment::Left, AlignmentOptions::default());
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
    let turning = has_right_to_left(text);
    for (line, steps) in (0..).zip(lines) {
        let (placed, width) = placed_chars(steps, &index);
        let behind = behind_last(&placed, width, rtl, turning);
        for char in placed {
            if let Some(slot) = places.get_mut(char.index)
                && slot.is_none()
            {
                *slot = Some(CaretPlace { x: char.caret(), line });
            }
        }
        last_width = width;
        end = CaretPlace { x: behind, line };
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
    let behind = behind_last(&placed, width, rtl, has_right_to_left(text));
    for char in placed {
        if let Some(slot) = offsets.get_mut(char.index) {
            *slot = char.caret();
        }
    }
    // Chars no cluster covers (a line break and what follows it) stand where the text before them ends.
    let mut last = 0.0;
    for (index, slot) in offsets.iter_mut().enumerate() {
        if slot.is_nan() {
            *slot = if index == chars { behind } else { last };
        }
        last = *slot;
    }
    offsets
}

#[cfg(test)]
#[path = "carets_tests.rs"]
mod tests;
