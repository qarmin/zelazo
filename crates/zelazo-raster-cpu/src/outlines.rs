use std::sync::Arc;

use rustc_hash::FxHashMap;
use tiny_skia::{Path, PathBuilder};
use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics};
use zelazo_text::{FontFace, PathCommand, glyph_path};
use zelazo_theme::TextHinting;

use crate::coverage::lowest_bit;

type GlyphKey = (u64, u32, u32, u32, TextHinting);

#[derive(Default)]
pub(crate) struct Outlines(FxHashMap<GlyphKey, Option<Arc<Outline>>>);

pub(crate) struct Outline {
    pub(crate) path: Path,
    /// Exponent of the lowest set bit over all point coordinates.
    pub(crate) grain: i32,
}

impl Outlines {
    /// The outline as a tiny-skia path, cached per face, glyph, size and hinting; spaces and failures cache as `None`.
    pub(crate) fn get(
        &mut self,
        face: &FontFace,
        (id, size, hinting): (u32, f32, TextHinting),
        found: &mut Diagnostics,
    ) -> Option<Arc<Outline>> {
        let key = (face.id, face.index, id, size.to_bits(), hinting);
        if let Some(cached) = self.0.get(&key) {
            return cached.clone();
        }
        let path = match glyph_path(face, id, size, hinting) {
            Ok(outline) => to_skia_path(&outline.commands).map(|path| {
                let grain = path
                    .points()
                    .iter()
                    .flat_map(|point| [point.x, point.y])
                    .map(lowest_bit)
                    .min()
                    .unwrap_or(i32::MAX);
                Arc::new(Outline { path, grain })
            }),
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

fn to_skia_path(commands: &[PathCommand]) -> Option<Path> {
    let mut builder = PathBuilder::new();
    for command in commands {
        match *command {
            PathCommand::MoveTo(x, y) => builder.move_to(x, y),
            PathCommand::LineTo(x, y) => builder.line_to(x, y),
            PathCommand::QuadTo(cx, cy, x, y) => builder.quad_to(cx, cy, x, y),
            PathCommand::CurveTo(c1x, c1y, c2x, c2y, x, y) => builder.cubic_to(c1x, c1y, c2x, c2y, x, y),
            PathCommand::Close => builder.close(),
        }
    }
    builder.finish()
}
