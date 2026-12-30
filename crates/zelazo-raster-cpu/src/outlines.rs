use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics};
use zelazo_text::{FontFace, glyph_path};
use zelazo_theme::TextHinting;

use crate::coverage::RasterPath;

type GlyphKey = (u64, u32, u32, u32, TextHinting);

/// What a glyph is drawn from.
#[derive(Clone)]
pub(crate) enum Shape {
    Outline(Arc<RasterPath>),
    /// The font has it in color (`pictures.rs`).
    Picture,
}

#[derive(Default)]
pub(crate) struct Outlines(FxHashMap<GlyphKey, Option<Shape>>);

impl Outlines {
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
            self.0.insert(key, Some(Shape::Picture));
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
        self.0.insert(key, shape.clone());
        shape
    }
}
