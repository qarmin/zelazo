use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics};
use zelazo_text::{FontFace, glyph_path};
use zelazo_theme::TextHinting;

use crate::coverage::RasterPath;

type GlyphKey = (u64, u32, u32, u32, TextHinting);

#[derive(Default)]
pub(crate) struct Outlines(FxHashMap<GlyphKey, Option<Arc<RasterPath>>>);

impl Outlines {
    /// The outline cached per face, glyph, size and hinting; spaces and failures cache as `None`.
    pub(crate) fn get(
        &mut self,
        face: &FontFace,
        (id, size, hinting): (u32, f32, TextHinting),
        found: &mut Diagnostics,
    ) -> Option<Arc<RasterPath>> {
        let key = (face.id, face.index, id, size.to_bits(), hinting);
        if let Some(cached) = self.0.get(&key) {
            return cached.clone();
        }
        let path = match glyph_path(face, id, size, hinting) {
            Ok(outline) => RasterPath::from_commands(&outline.commands).map(Arc::new),
            Err(error) => {
                let message = format!("glyph {id} cannot be drawn: {error}");
                found.push(
                    Diagnostic::new(Code::GlyphUnavailable, message).with("glyph", DataValue::Int(i64::from(id))),
                );
                None
            }
        };
        self.0.insert(key, path.clone());
        path
    }
}
