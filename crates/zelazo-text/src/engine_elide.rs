//! Text cut short with an ellipsis: one line at its end (`TextOverflow::Ellipsis`) or in its middle
//! (`TextOverflow::EllipsisMiddle`), or after a number of wrapped lines (`TextOverflow::EllipsisAfter`).

use std::{borrow::Cow, num::NonZeroU8, sync::Arc};

use zelazo_ir::{TextOverflow, WritingDirection};
use zelazo_theme::Typography;

use super::{ELLIPSIS, TextEngine, first_line};
use crate::{base::Base, carets::painted, style::StyleKey};

/// The cache slot of a line elided in the middle; the other slots are the number of lines (0 for one line).
const MIDDLE_SLOT: u16 = u16::MAX;

/// The typography of what is left of a text from the byte `start` on.
fn from_byte(typography: &Typography, start: usize) -> Cow<'_, Typography> {
    if typography.parts.is_empty() {
        Cow::Borrowed(typography)
    } else {
        Cow::Owned(typography.rest_from(start))
    }
}

impl TextEngine {
    /// What `text` is shortened to in a box `room` wide; `None` for one that is shown whole or cut by whoever paints it.
    pub(super) fn cut(
        &mut self,
        text: &str,
        typography: &Typography,
        room: f32,
        overflow: TextOverflow,
        direction: WritingDirection,
    ) -> Option<Arc<str>> {
        let shown = match overflow {
            TextOverflow::Wrap | TextOverflow::BreakWords | TextOverflow::Clip | TextOverflow::Visible => return None,
            TextOverflow::Ellipsis => self.elide(text, typography, room, direction),
            TextOverflow::EllipsisAfter(lines) => self.elide_lines(text, typography, Some(room), lines, direction),
            TextOverflow::EllipsisMiddle => self.elide_middle(text, typography, room, direction),
        };
        (*shown != *text).then_some(shown)
    }

    /// Whether `shown`, cut at the widths of the chars it had, is wider than `width` by itself: from the right the
    /// ellipsis or a full stop stands left of the words, without the kerning it had behind them.
    fn still_too_wide(&mut self, shown: &str, typography: &Typography, width: f32, base: Base) -> bool {
        base != Base::Own && self.shape_on(shown, typography, None, base).width > width
    }

    /// The first line of `text`, shortened until it and an ellipsis fit in `width`; the line itself when it fits.
    /// `direction` is that of the area the text is painted in, here and below.
    pub fn elide(&mut self, text: &str, typography: &Typography, width: f32, direction: WritingDirection) -> Arc<str> {
        let (typography, base) = (&*painted(typography, direction), Base::in_area(direction));
        let key = (StyleKey::of(typography), width.to_bits(), 0, base);
        if let Some(found) = self.elided.get(&key, text) {
            return found;
        }
        let line = first_line(text);
        let whole = line.len() == text.len() && self.shape_on(line, typography, None, base).width <= width;
        let shown: Arc<str> = if whole {
            line.into()
        } else {
            let room = width - self.shape(ELLIPSIS, &typography.without_parts(), None).width;
            let offsets = self.widths_up_to(line, typography, base);
            // Offset `n` is where the text ends after `n` chars.
            let mut fits = offsets.partition_point(|offset| *offset <= room).saturating_sub(1);
            loop {
                let end = line.char_indices().nth(fits).map_or(line.len(), |(index, _)| index);
                let kept = line.get(..end).unwrap_or(line).trim_end();
                let shown = format!("{kept}{ELLIPSIS}");
                if fits == 0 || !self.still_too_wide(&shown, typography, width, base) {
                    break shown.into();
                }
                fits -= 1;
            }
        };
        self.elided.insert(key, text, Arc::clone(&shown));
        shown
    }

    /// The first line of `text` with chars dropped from its middle until its start, an ellipsis and its end fit in
    /// `width`, the start getting half of the room; the line itself when it fits.
    pub fn elide_middle(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        direction: WritingDirection,
    ) -> Arc<str> {
        let (typography, base) = (&*painted(typography, direction), Base::in_area(direction));
        let key = (StyleKey::of(typography), width.to_bits(), MIDDLE_SLOT, base);
        if let Some(found) = self.elided.get(&key, text) {
            return found;
        }
        let line = first_line(text);
        let offsets = self.widths_up_to(line, typography, base);
        let whole_width = offsets.last().copied().unwrap_or(0.0);
        let shown: Arc<str> = if line.len() == text.len() && whole_width <= width {
            line.into()
        } else {
            let room = width - self.shape(ELLIPSIS, &typography.without_parts(), None).width;
            // Offset `n` is where the line ends after `n` chars, so the chars from `n` on are `whole - offset` wide.
            let mut head = offsets
                .partition_point(|offset| *offset <= room / 2.0)
                .saturating_sub(1);
            let head_width = offsets.get(head).copied().unwrap_or(0.0);
            let mut tail = head
                + offsets
                    .get(head..)
                    .unwrap_or_default()
                    .partition_point(|offset| whole_width - *offset > room - head_width);
            let byte = |chars: usize| line.char_indices().nth(chars).map_or(line.len(), |(index, _)| index);
            let chars = offsets.len().saturating_sub(1);
            loop {
                let start = line.get(..byte(head)).unwrap_or_default().trim_end();
                let end = line.get(byte(tail)..).unwrap_or_default().trim_start();
                let shown = format!("{start}{ELLIPSIS}{end}");
                if (head == 0 && tail >= chars) || !self.still_too_wide(&shown, typography, width, base) {
                    break shown.into();
                }
                if chars - tail.min(chars) > head {
                    tail += 1;
                } else {
                    head -= 1;
                }
            }
        };
        self.elided.insert(key, text, Arc::clone(&shown));
        shown
    }

    /// `text` cut after `lines` lines broken at `width` (or at its own line breaks without one), the last line kept
    /// shortened until it and an ellipsis fit; the text itself when it has no more lines than that.
    pub fn elide_lines(
        &mut self,
        text: &str,
        typography: &Typography,
        width: Option<f32>,
        lines: NonZeroU8,
        direction: WritingDirection,
    ) -> Arc<str> {
        let (typography, base) = (&*painted(typography, direction), Base::in_area(direction));
        let key = (
            StyleKey::of(typography),
            width.map_or(u32::MAX, f32::to_bits),
            u16::from(lines.get()),
            base,
        );
        if let Some(found) = self.elided.get(&key, text) {
            return found;
        }
        let shaped = self.shape_on(text, typography, width, base);
        let allowed = usize::from(lines.get());
        let too_wide = width.and_then(|width| {
            shaped
                .lines
                .iter()
                .take(allowed)
                .enumerate()
                .find(|(_, line)| line.width > width)
                .map(|(index, line)| (index, line.text.clone(), width))
        });
        let start = match (too_wide, shaped.lines.get(allowed - 1)) {
            // A word wider than the box is broken between characters, like Pango's WRAP_WORD_CHAR, unless its line
            // is the last one shown, which is cut with an ellipsis below.
            (Some((index, wide, width)), _) if index + 1 < allowed => {
                let shown = self.break_wide_word(text, wide, typography, width, (allowed - index - 1, direction));
                self.elided.insert(key, text, Arc::clone(&shown));
                return shown;
            }
            (Some((_, wide, _)), _) => wide.start,
            (None, Some(last)) if shaped.lines.len() > allowed => last.text.start,
            _ => return text.into(),
        };
        let kept = text.get(..start).unwrap_or_default();
        let last = format!(
            "{}{ELLIPSIS}",
            first_line(text.get(start..).unwrap_or_default()).trim_end()
        );
        let tail = match width {
            Some(width) => self.elide(&last, &from_byte(typography, start), width, direction),
            None => last.into(),
        };
        let shown: Arc<str> = format!("{kept}{tail}").into();
        self.elided.insert(key, text, Arc::clone(&shown));
        shown
    }

    /// `text` with a forced line break inside the word at `wide` after as many characters as fit in `width`, the rest
    /// laid out again in the `lines_left` lines below it.
    fn break_wide_word(
        &mut self,
        text: &str,
        wide: std::ops::Range<usize>,
        typography: &Typography,
        width: f32,
        (lines_left, direction): (usize, WritingDirection),
    ) -> Arc<str> {
        let word = text.get(wide.clone()).unwrap_or_default();
        let offsets = self.widths_up_to(word, &from_byte(typography, wide.start), Base::in_area(direction));
        // Offset `n` is where the word ends after `n` chars; at least one char goes on the line so the rest gets shorter.
        let fits = offsets
            .partition_point(|offset| *offset <= width)
            .saturating_sub(1)
            .max(1);
        let cut = wide.start + word.char_indices().nth(fits).map_or(word.len(), |(index, _)| index);
        let (head, rest) = text.split_at(cut);
        let Some(lines_left) = u8::try_from(lines_left).ok().and_then(NonZeroU8::new) else {
            return text.into();
        };
        if rest.is_empty() {
            return text.into();
        }
        let tail = self.elide_lines(rest, &from_byte(typography, cut), Some(width), lines_left, direction);
        format!("{head}\n{tail}").into()
    }
}
