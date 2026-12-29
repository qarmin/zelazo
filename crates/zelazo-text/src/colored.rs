//! Glyphs a font has only as pictures: layers of colors (`COLR`) or bitmaps (`CBDT`, `sbix`), as emoji fonts do. The
//! renderers draw outlines, so such a glyph leaves a gap in its text.

use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    bitmap::BitmapStrikes,
    color::ColorGlyphCollection,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlineGlyph, OutlinePen},
    raw::TableProvider,
};

use crate::shaped::GlyphRun;

#[derive(Default)]
struct Ink(bool);

impl OutlinePen for Ink {
    fn move_to(&mut self, _: f32, _: f32) {}

    fn line_to(&mut self, _: f32, _: f32) {
        self.0 = true;
    }

    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 = true;
    }

    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 = true;
    }

    fn close(&mut self) {}
}

fn has_ink(outline: &OutlineGlyph<'_>) -> bool {
    let mut ink = Ink::default();
    let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
    outline.draw(settings, &mut ink).is_ok() && ink.0
}

impl GlyphRun {
    /// How many glyphs of the run its font has only as pictures, with no outline to draw.
    pub fn only_pictures(&self) -> usize {
        let Ok(font) = FontRef::from_index(self.face.bytes(), self.face.index) else {
            return 0;
        };
        let bitmaps = BitmapStrikes::new(&font);
        if bitmaps.is_empty() && font.colr().is_err() {
            return 0;
        }
        let (layers, outlines) = (ColorGlyphCollection::new(&font), font.outline_glyphs());
        let is_picture = |id: GlyphId| {
            let pictured = layers.get(id).is_some() || bitmaps.iter().any(|strike| strike.get(id).is_some());
            pictured && !outlines.get(id).is_some_and(|outline| has_ink(&outline))
        };
        let ids = self.glyphs.iter().map(|glyph| GlyphId::new(glyph.id));
        ids.filter(|id| is_picture(*id)).count()
    }
}
