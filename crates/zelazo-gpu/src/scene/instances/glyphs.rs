//! Where the glyphs of a text go: the atlas variant of each and the whole pixel it is placed from.

use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, Op};
use zelazo_text::{FontFace, GlyphRun, PositionedGlyph, ShapedText, SharedText};
use zelazo_theme::TextRaster;

use crate::scene::atlas::{GlyphKey, SUBPIXEL_STEPS_X, SUBPIXEL_STEPS_Y};

/// A glyph origin as a whole pixel and the nearest subpixel step after it.
pub(super) fn split(position: f32, steps: u32) -> (f32, u32) {
    let steps = steps as f32;
    let scaled = (position * steps).round();
    let whole = (scaled / steps).floor();
    (whole, (scaled - whole * steps) as u32)
}

/// The atlas key of a glyph of a text whose box starts at `origin`, and the whole pixels its bitmap is placed from.
pub(super) fn glyph_at(
    run: &GlyphRun,
    glyph: &PositionedGlyph,
    origin: (f32, f32),
    raster: TextRaster,
) -> (GlyphKey, f32, f32) {
    let (x, step_x) = split(origin.0 + glyph.x, raster.position.steps().min(SUBPIXEL_STEPS_X));
    let (y, step_y) = split(origin.1 + glyph.y, SUBPIXEL_STEPS_Y);
    let key = GlyphKey {
        face: run.face.id,
        index: run.face.index,
        glyph: glyph.id,
        size: run.font_size.to_bits(),
        step_x,
        step_y,
        raster,
        ink: 0,
    };
    (key, x, y)
}

/// The glyphs of `shaped`, a text whose box starts at `origin`, that reach into `visible`, by run.
pub(super) fn visible_glyphs<'a>(
    text: &SharedText,
    shaped: &'a ShapedText,
    (x, y): (f32, f32),
    visible: Rect,
) -> impl Iterator<Item = (&'a GlyphRun, &'a [PositionedGlyph])> + use<'a> {
    let window = [visible.x - x, visible.y - y, visible.right() - x, visible.bottom() - y];
    text.with(|engine| engine.glyphs_within(shaped, window))
}

/// Every glyph `build_one` asks the atlas for when it builds `list` for `window`, in the order it asks.
pub(crate) fn text_glyphs(
    list: &DisplayList,
    window: Rect,
    text: &SharedText,
    mut each: impl FnMut(GlyphKey, &FontFace, f32),
) {
    for command in &list.commands {
        let Op::Text {
            raster,
            rect,
            wrap,
            text: content,
            typography,
            placement,
            ..
        } = &command.op
        else {
            continue;
        };
        let Some(visible) = command.bounds().and_then(|bounds| bounds.intersect(window)) else {
            continue;
        };
        let shaped =
            text.with(|engine| engine.shape_placed(content, typography, (rect.width, rect.height, *wrap), *placement));
        for (run, glyphs) in visible_glyphs(text, &shaped, (rect.x, rect.y), visible) {
            for glyph in glyphs {
                let (key, _, _) = glyph_at(run, glyph, (rect.x, rect.y), *raster);
                each(key, &run.face, run.font_size);
            }
        }
    }
}
