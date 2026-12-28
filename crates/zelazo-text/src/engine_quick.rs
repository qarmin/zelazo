use std::sync::Arc;

use zelazo_theme::Typography;

use super::{TextEngine, lines};
use crate::{
    base::Base,
    quick::{Expected, SAMPLES, qualifies, sample_widths},
    shaped::{ContentWidths, ShapedText},
    style::StyleKey,
};

impl TextEngine {
    /// `text` on one line per paragraph.
    pub(super) fn whole(&mut self, text: &str, style: &StyleKey, typography: &Typography) -> Arc<ShapedText> {
        if let Some((found, _)) = self.quick(text, style, typography) {
            return found;
        }
        let layout = &mut self.built(text, style, typography).layout;
        let whole = Arc::new(lines(layout, text, typography, None));
        self.shaped.insert((style.clone(), None), text, Arc::clone(&whole));
        whole
    }

    /// A short plain label shaped without parley (see `quick`), kept in the caches as if parley had set it.
    pub(super) fn quick(
        &mut self,
        text: &str,
        style: &StyleKey,
        typography: &Typography,
    ) -> Option<(Arc<ShapedText>, ContentWidths)> {
        if !qualifies(text, style) {
            return None;
        }
        if !self.quick.knows(style) {
            let expected = SAMPLES.map(|sample| {
                let mut layout = self.build(sample, typography);
                let measured = layout.calculate_content_widths();
                let widths = ContentWidths {
                    min: measured.min,
                    max: measured.max,
                };
                let wrapped = sample_widths(widths)
                    .map(|width| (width, lines(&mut layout, sample, typography, Some(width))))
                    .into();
                Expected {
                    text: sample,
                    widths,
                    shaped: lines(&mut layout, sample, typography, None),
                    wrapped,
                }
            });
            self.quick.learn(style, &expected);
        }
        let (shaped, widths) = self.quick.shape(style, text)?;
        let shaped = Arc::new(shaped);
        self.widths.insert((style.clone(), Base::Own), text, widths);
        self.shaped.insert((style.clone(), None), text, Arc::clone(&shaped));
        Some((shaped, widths))
    }

    /// A plain label too wide for `width` broken into lines without parley, when its style breaks lines on that path.
    pub(super) fn quick_wrapped(&mut self, text: &str, style: &StyleKey, width: f32) -> Option<Arc<ShapedText>> {
        if !qualifies(text, style) {
            return None;
        }
        self.quick.wrap(style, text, width).map(Arc::new)
    }
}
