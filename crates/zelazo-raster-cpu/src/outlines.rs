use std::sync::Arc;

use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics};
use zelazo_text::{FontFace, glyph_path};
use zelazo_theme::TextHinting;

use crate::{
    coverage::RasterPath,
    recent::{Limits, Recent},
};

type GlyphKey = (u64, u32, u32, u32, TextHinting);

/// What a glyph is drawn from.
#[derive(Clone)]
pub(crate) enum Shape {
    Outline(Arc<RasterPath>),
    /// The font has it in color (`pictures.rs`).
    Picture,
}

/// Some thousands of Chinese characters at one size, or every size of a zoom over a page of Latin text.
const LIMITS: Limits = Limits {
    passes: None,
    bytes: 16 << 20,
};

pub(crate) struct Outlines(Recent<GlyphKey, Option<Shape>>);

impl Default for Outlines {
    fn default() -> Self {
        Self(Recent::new(LIMITS))
    }
}

impl Outlines {
    pub(crate) fn next_pass(&mut self) {
        self.0.next_pass();
    }

    /// The shape cached per face, glyph, size and hinting; spaces and failures cache as `None`.
    pub(crate) fn get(
        &mut self,
        face: &FontFace,
        (id, size, hinting): (u32, f32, TextHinting),
        found: &mut Diagnostics,
    ) -> Option<Shape> {
        let key = (face.id, face.index, id, size.to_bits(), hinting);
        if let Some(cached) = self.0.get(&key) {
            return cached.clone();
        }
        if face.has_picture(id, size) {
            self.0.insert(key, Some(Shape::Picture), 0);
            return Some(Shape::Picture);
        }
        let shape = match glyph_path(face, id, size, hinting) {
            Ok(outline) => RasterPath::from_commands(&outline.commands).map(|path| Shape::Outline(Arc::new(path))),
            Err(error) => {
                let message = format!("glyph {id} cannot be drawn: {error}");
                found.push(
                    Diagnostic::new(Code::GlyphUnavailable, message).with("glyph", DataValue::Int(i64::from(id))),
                );
                None
            }
        };
        let bytes = match &shape {
            Some(Shape::Outline(path)) => path.bytes(),
            Some(Shape::Picture) | None => 0,
        };
        self.0.insert(key, shape.clone(), bytes);
        shape
    }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::TextPlacement;
    use zelazo_text::SharedText;
    use zelazo_theme::Theme;

    use super::*;

    #[test]
    fn thousands_of_sizes_take_no_more_than_the_limit() {
        let text = SharedText::new();
        let typography = Theme::dark().typography.get("body").cloned().expect("body style");
        let shaped = text.with(|engine| {
            engine.shape_placed(
                "zelazo @&% 0123",
                &typography,
                (400.0, 40.0, None),
                TextPlacement::default(),
            )
        });
        let (mut outlines, mut found) = (Outlines::default(), Diagnostics::default());
        let mut made = 0;
        for step in 0..4000_u16 {
            outlines.next_pass();
            let size = 8.0 + f32::from(step) / 16.0;
            for run in &shaped.runs {
                for glyph in &run.glyphs {
                    let hinting = TextHinting::default();
                    let shape = outlines.get(&run.face, (glyph.id, size, hinting), &mut found);
                    if let Some(Shape::Outline(path)) = shape {
                        made += path.bytes();
                    }
                }
            }
            assert!(outlines.0.bytes() < LIMITS.bytes + (64 << 10));
        }
        assert!(
            made > 2 * LIMITS.bytes,
            "{made} bytes of outlines are too few to fill the cache"
        );
    }
}
