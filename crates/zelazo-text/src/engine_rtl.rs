//! Text set right to left as its base direction (`WritingDirection::Rtl`): bidi orders neutral characters by it, so
//! "999+" reads "+999". Always shaped by parley, never by the quick path for plain labels.

use std::sync::Arc;

use parley::{Alignment, AlignmentOptions, BaseDirection};
use zelazo_theme::Typography;

use super::TextEngine;
use crate::{
    shaped::{ShapedText, collect},
    style::StyleKey,
};

impl TextEngine {
    /// `text` right to left, wrapped at `max_width` (one line per paragraph without), each line from the left edge:
    /// the one who places it aligns it.
    pub fn shape_rtl(&mut self, text: &str, typography: &Typography, max_width: Option<f32>) -> Arc<ShapedText> {
        let key = (StyleKey::of(typography), max_width.map(f32::to_bits));
        if let Some(found) = self.rtl.get(&key, text) {
            return found;
        }
        let mut layout = self.build_directed(text, typography, BaseDirection::Rtl);
        layout.set_alignment(Alignment::Left, AlignmentOptions::default());
        layout.break_all_lines(max_width);
        let shaped = Arc::new(collect(&layout));
        self.rtl.insert(key, text, Arc::clone(&shaped));
        shaped
    }
}
