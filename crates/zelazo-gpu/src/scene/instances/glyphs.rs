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
    };
    (key, x, y)
}

/// The part of `shaped`, a text whose box starts at `top`, whose lines reach into `visible`.
pub(super) fn visible_runs<'a>(text: &SharedText, shaped: &'a ShapedText, top: f32, visible: Rect) -> &'a [GlyphRun] {
    text.with(|engine| engine.runs_between(shaped, visible.y - top, visible.bottom() - top))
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
        for run in visible_runs(text, &shaped, rect.y, visible) {
            for glyph in &run.glyphs {
                let (key, _, _) = glyph_at(run, glyph, (rect.x, rect.y), *raster);
                each(key, &run.face, run.font_size);
            }
        }
    }
}
