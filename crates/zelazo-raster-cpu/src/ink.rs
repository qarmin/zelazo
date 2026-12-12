use zelazo_scene::{InkReach, Op, TextInk};
use zelazo_text::SharedText;

/// The ink of texts as both renderers draw them: shaped by `text`, whose fonts are at `fonts` (anything that changes
/// which fonts it has changes it).
pub struct ShapedInk<'a> {
    pub text: &'a SharedText,
    pub fonts: u64,
}

impl TextInk for ShapedInk<'_> {
    fn revision(&self) -> u64 {
        self.fonts
    }

    fn reach(&self, op: &Op) -> Option<InkReach> {
        let Op::Text {
            rect,
            wrap,
            text,
            typography,
            placement,
            raster,
            decoration,
            ..
        } = op
        else {
            return None;
        };
        let ink = self.text.with(|engine| {
            engine.ink(
                text,
                typography,
                (rect.width, rect.height, *wrap),
                (*placement, *decoration, *raster),
            )
        });
        Some(ink.map_or_else(InkReach::default, |ink| InkReach::of(ink, (rect.width, rect.height))))
    }
}
