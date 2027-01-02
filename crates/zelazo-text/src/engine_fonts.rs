//! The fonts of an engine: the system's behind the bundled ones, and those an application adds.

use std::sync::Arc;

use parley::fontique::{Blob, Collection};
use zelazo_theme::{FontFamily, TextAdvances, Typography};

use super::{FontError, TextEngine};
use crate::han::HanVariant;

/// The glyph a font draws for a character it lacks.
const NOTDEF: u32 = 0;

/// What a text is set in to see whether the fonts have it: every family falls back to the same ones.
const PLAIN: Typography = Typography {
    family: FontFamily::Sans,
    size: 16.0,
    weight: 400,
    line_height: 24.0,
    letter_spacing: 0.0,
    italic: false,
    advances: TextAdvances::Fractional,
    features: Vec::new(),
    parts: Vec::new(),
};

impl TextEngine {
    /// The system's fonts as a fallback for characters the bundled ones lack (CJK, symbols): what a window shows.
    /// The bundled fonts still win for every character they have, even over a system font of the same name.
    #[cfg(feature = "system-fonts")]
    pub fn with_system_fonts() -> Self {
        // The direct dependency on fontique is what loads fontconfig at run time instead of linking it.
        let collection = fontique::Collection::new(fontique::CollectionOptions {
            shared: false,
            system_fonts: true,
        });
        Self::with_collection(collection, true)
    }

    /// The same added fonts over the system's fonts.
    #[cfg(feature = "system-fonts")]
    pub fn with_system_fonts_like(&self) -> Self {
        let mut engine = Self::with_system_fonts();
        if let Some(han) = self.han {
            han.prefer_in(&mut engine.fonts.collection);
        }
        engine.han = self.han;
        engine.han_changes = self.han_changes;
        for blob in &self.added_data {
            for name in register(&mut engine.fonts.collection, blob) {
                if !engine.added.contains(&name) {
                    engine.added.push(name);
                }
            }
            engine.added_data.push(blob.clone());
        }
        engine.order_added();
        engine
    }

    /// The bytes of every font added with `add_font`.
    pub fn added_fonts(&self) -> Vec<Vec<u8>> {
        self.added_data.iter().map(|blob| blob.data().to_vec()).collect()
    }

    /// Grows with every font added, with the system's fonts loaded and with another language: what was shaped
    /// before may shape to other glyphs after.
    pub fn fonts_revision(&self) -> usize {
        self.added_data.len() + usize::from(self.system) + self.han_changes
    }

    /// Puts the system's fonts behind the bundled and added ones, as `with_system_fonts_like` makes them: for a window
    /// that loads them only once a text lacks a character, which saves a device whose texts never do the scan of
    /// every font installed. False when the engine has them already or is built without them.
    #[cfg_attr(
        not(feature = "system-fonts"),
        expect(
            clippy::unused_self,
            clippy::needless_pass_by_ref_mut,
            reason = "an engine built without the system's fonts never loads them"
        )
    )]
    pub fn load_system_fonts(&mut self) -> bool {
        #[cfg(feature = "system-fonts")]
        if !self.system {
            *self = self.with_system_fonts_like();
            return true;
        }
        false
    }

    /// Lets `can_draw` load the system's fonts when the others lack a character.
    pub fn load_system_fonts_when_missing(&mut self) {
        self.system_when_missing = true;
    }

    /// Whether the fonts have a glyph for every character of `text`.
    pub fn can_draw(&mut self, text: &str) -> bool {
        let complete = self.has_glyphs(text);
        if complete || !std::mem::take(&mut self.system_when_missing) {
            return complete;
        }
        self.load_system_fonts() && self.has_glyphs(text)
    }

    fn has_glyphs(&mut self, text: &str) -> bool {
        let shaped = self.shape(text, &PLAIN, None);
        let mut runs = shaped.runs.iter();
        runs.all(|run| run.glyphs.iter().all(|glyph| glyph.id != NOTDEF) && run.undrawable_pictures() == 0)
    }

    pub fn uses_system_fonts(&self) -> bool {
        self.system
    }

    /// Adds the fonts in `data` (a TTF, OTF or collection); their families are tried for characters the theme's family
    /// lacks, before anything else. Returns the family names added. Shaped text cached so far is dropped.
    pub fn add_font(&mut self, data: Vec<u8>) -> Result<Vec<String>, FontError> {
        let blob = Blob::new(Arc::new(data));
        let mut names = register(&mut self.fonts.collection, &blob);
        names.retain(|name| !self.added.contains(name));
        if names.is_empty() {
            return Err(FontError::NoFont);
        }
        self.added.extend(names.iter().cloned());
        self.added_data.push(blob);
        self.order_added();
        self.forget_shapes();
        Ok(names)
    }

    /// The language of the texts as a BCP 47 tag: Chinese, Japanese and Korean draw the same Han characters differently, so
    /// with one of them the added families of its region (`Noto Sans CJK TC`) are tried before those of the others, the
    /// system is asked for its font, and a font with the shapes of several languages gives the right ones. Another language
    /// leaves them as the fonts are registered and the system's own language has it. True when that changed; what was
    /// shaped is dropped then.
    pub fn set_language(&mut self, tag: Option<&str>) -> bool {
        let han = tag.and_then(HanVariant::of_language);
        if han == self.han {
            return false;
        }
        self.han = han;
        self.han_changes += 1;
        #[cfg(feature = "system-fonts")]
        if self.system {
            *self = self.with_system_fonts_like();
            return true;
        }
        self.order_added();
        self.forget_shapes();
        true
    }

    /// Whose shapes Han characters take (see `set_language`).
    pub fn han_variant(&self) -> Option<HanVariant> {
        self.han
    }

    /// The variant of another engine, for a new one.
    pub(crate) fn take_han(&mut self, han: Option<HanVariant>) {
        self.han = han;
        self.order_added();
    }

    fn order_added(&mut self) {
        self.tried.clone_from(&self.added);
        if let Some(han) = self.han {
            han.order(&mut self.tried);
        }
    }

    fn forget_shapes(&mut self) {
        self.shaped.clear();
        self.widths.clear();
        self.carets.clear();
        self.places.clear();
        self.placed.clear();
        self.elided.clear();
        self.based.clear();
        self.breaking.clear();
        self.last = None;
    }

    pub fn family_names(&mut self) -> Vec<String> {
        self.fonts.collection.family_names().map(str::to_owned).collect()
    }
}

/// The names of the families in `blob`, in the order of the file. fontique gives them in a random one, and the first
/// family that has a character draws it.
fn register(collection: &mut Collection, blob: &Blob<u8>) -> Vec<String> {
    let mut families = collection.register_fonts(blob.clone(), None);
    families.sort_by_key(|(_, fonts)| fonts.iter().map(parley::fontique::FontInfo::index).min());
    families
        .into_iter()
        .filter_map(|(family, _)| collection.family_name(family).map(str::to_owned))
        .collect()
}
