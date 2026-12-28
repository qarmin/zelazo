//! Text set on another base direction than that of its first letter: in a right-to-left area (`WritingDirection::Rtl`)
//! bidi orders neutral characters by it, so "999+" reads "+999", and a paragraph follows the text it stands in.
//! Always shaped by parley, never by the quick path for plain labels.

use std::sync::Arc;

use zelazo_ir::WritingDirection;
use zelazo_theme::Typography;

use super::{FITS_SLACK, TextEngine, lines};
use crate::{base::Base, carets::painted, shaped::ShapedText, style::StyleKey};

impl TextEngine {
    /// `text` right to left, wrapped at `max_width` (one line per paragraph without), each line from the left edge:
    /// the one who places it aligns it.
    pub fn shape_rtl(&mut self, text: &str, typography: &Typography, max_width: Option<f32>) -> Arc<ShapedText> {
        let direction = WritingDirection::Rtl;
        self.shape_on(text, &painted(typography, direction), max_width, Base::Given(direction))
    }

    /// `shape` of `text` set on `base`.
    pub(crate) fn shape_on(
        &mut self,
        text: &str,
        typography: &Typography,
        max_width: Option<f32>,
        base: Base,
    ) -> Arc<ShapedText> {
        let base = base.needed_by(text);
        if base == Base::Own {
            return self.shape(text, typography, max_width);
        }
        let key = (StyleKey::of(typography), max_width.map(f32::to_bits), base);
        if let Some(found) = self.based.get(&key, text) {
            return found;
        }
        let shaped = if let Some(joined) = self.shape_paragraphs(text, typography, max_width, base) {
            joined
        } else {
            if let Some(width) = max_width {
                // As in `shape`: a text that fits is the one set without a limit.
                let whole = self.shape_on(text, typography, None, base);
                if whole.width + FITS_SLACK < width {
                    self.based.insert_shared(key, text, Arc::clone(&whole));
                    return whole;
                }
            }
            let layout = &mut self.built_on(text, &key.0, typography, base).layout;
            Arc::new(lines(layout, text, typography, max_width))
        };
        self.based.insert(key, text, Arc::clone(&shaped));
        shaped
    }
}
