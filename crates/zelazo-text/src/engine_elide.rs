//! Text cut short with an ellipsis: one line (`TextOverflow::Ellipsis`) or after a number of wrapped lines
//! (`TextOverflow::EllipsisAfter`).

use std::{num::NonZeroU8, sync::Arc};

use zelazo_theme::Typography;

use super::{ELLIPSIS, TextEngine, first_line};
use crate::style::StyleKey;

impl TextEngine {
    /// The first line of `text`, shortened until it and an ellipsis fit in `width`; the line itself when it fits.
    pub fn elide(&mut self, text: &str, typography: &Typography, width: f32) -> Arc<str> {
        let key = (StyleKey::of(typography), width.to_bits(), 0);
        if let Some(found) = self.elided.get(&key, text) {
            return found;
        }
        let line = first_line(text);
        let whole = line.len() == text.len() && self.shape(line, typography, None).width <= width;
        let shown: Arc<str> = if whole {
            line.into()
        } else {
            let room = width - self.shape(ELLIPSIS, typography, None).width;
            let offsets = self.caret_offsets(line, typography);
            // Offset `n` is where the text ends after `n` chars.
            let fits = offsets.partition_point(|offset| *offset <= room).saturating_sub(1);
            let end = line.char_indices().nth(fits).map_or(line.len(), |(index, _)| index);
            let kept = line.get(..end).unwrap_or(line).trim_end();
            format!("{kept}{ELLIPSIS}").into()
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
    ) -> Arc<str> {
        let key = (
            StyleKey::of(typography),
            width.map_or(u32::MAX, f32::to_bits),
            lines.get(),
        );
        if let Some(found) = self.elided.get(&key, text) {
            return found;
        }
        let shaped = self.shape(text, typography, width);
        let allowed = usize::from(lines.get());
        // A word wider than the box stays whole on its line: that line is the last one shown, cut to fit.
        let too_wide = width.and_then(|width| shaped.lines.iter().take(allowed).find(|line| line.width > width));
        let start = match (too_wide, shaped.lines.get(allowed - 1)) {
            (Some(wide), _) => wide.text.start,
            (None, Some(last)) if shaped.lines.len() > allowed => last.text.start,
            _ => return text.into(),
        };
        let kept = text.get(..start).unwrap_or_default();
        let last = format!(
            "{}{ELLIPSIS}",
            first_line(text.get(start..).unwrap_or_default()).trim_end()
        );
        let tail = match width {
            Some(width) => self.elide(&last, typography, width),
            None => last.into(),
        };
        let shown: Arc<str> = format!("{kept}{tail}").into();
        self.elided.insert(key, text, Arc::clone(&shown));
        shown
    }
}
