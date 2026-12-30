//! Text whose words may break (`TextOverflow::BreakWords`): one wider than the width starts a line of its own and goes
//! on in the next one between two graphemes, as in the text area of a browser.

use std::sync::Arc;

use zelazo_theme::Typography;

use super::{TextEngine, lines_with, paragraphs::joined, splits_in};
use crate::{base::Base, shaped::ShapedText, style::StyleKey};

/// What becomes of a word wider than the width its text is broken at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Words {
    /// It sticks out of its line.
    Whole,
    Broken,
}

impl TextEngine {
    /// `Broken` only when `text` has a word wider than `width`, so that every other text is the one set with whole words.
    pub(crate) fn words_at(&mut self, text: &str, typography: &Typography, width: f32, base: Base) -> Words {
        if self.content_widths_on(text, typography, base).min > width {
            Words::Broken
        } else {
            Words::Whole
        }
    }

    /// `shape_on` at `width` with words that may break.
    pub(crate) fn shape_breaking(
        &mut self,
        text: &str,
        typography: &Typography,
        width: f32,
        base: Base,
    ) -> Arc<ShapedText> {
        let base = base.needed_by(text);
        let key = (StyleKey::of(typography), width.to_bits(), base);
        if let Some(found) = self.breaking.get(&key, text) {
            return found;
        }
        let shaped = if splits_in(text, typography) {
            let base = base.of_paragraphs(text);
            Arc::new(joined(self, text, |engine, paragraph| {
                engine.shape_breaking(paragraph, typography, width, base)
            }))
        } else if self.words_at(text, typography, width, base) == Words::Whole {
            let whole = self.shape_on(text, typography, Some(width), base);
            self.breaking.insert_shared(key, text, Arc::clone(&whole));
            return whole;
        } else {
            let layout = &mut self.built_with(text, &key.0, typography, (base, Words::Broken)).layout;
            Arc::new(lines_with(layout, text, typography, Some(width), Words::Broken))
        };
        self.breaking.insert(key, text, Arc::clone(&shaped));
        shaped
    }
}

#[cfg(test)]
#[path = "engine_words_tests.rs"]
mod tests;
