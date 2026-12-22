//! Text set right to left as its base direction (`WritingDirection::Rtl`): bidi orders neutral characters by it, so
//! "999+" reads "+999". Always shaped by parley, never by the quick path for plain labels.

use std::sync::Arc;

use parley::{Alignment, AlignmentOptions, BaseDirection};
use zelazo_ir::TextOverflow;
use zelazo_theme::Typography;

use super::{TextEngine, first_line};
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

    /// What a text node shows right to left in a box `room` wide, as `shape_placed` does left to right.
    pub(super) fn shape_rtl_placed(
        &mut self,
        text: &str,
        typography: &Typography,
        room: f32,
        overflow: TextOverflow,
    ) -> Arc<ShapedText> {
        match overflow {
            TextOverflow::Wrap => self.shape_rtl(text, typography, Some(room)),
            TextOverflow::Clip | TextOverflow::Visible => self.shape_rtl(first_line(text), typography, None),
            TextOverflow::Ellipsis => {
                let shown = self.elide(text, typography, room);
                self.shape_rtl(&shown, typography, None)
            }
            TextOverflow::EllipsisAfter(lines) => {
                let shown = self.elide_lines(text, typography, Some(room), lines);
                self.shape_rtl(&shown, typography, Some(room))
            }
            TextOverflow::EllipsisMiddle => {
                let shown = self.elide_middle(text, typography, room);
                self.shape_rtl(&shown, typography, None)
            }
        }
    }
}
