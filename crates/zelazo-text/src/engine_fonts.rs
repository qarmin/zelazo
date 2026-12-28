//! The fonts of an engine: the system's behind the bundled ones, and those an application adds.

use std::sync::Arc;

use parley::fontique::Blob;

use super::{FontError, TextEngine};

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
        for blob in &self.added_data {
            let names = engine.fonts.collection.register_fonts(blob.clone(), None);
            for (family, _) in names {
                if let Some(name) = engine.fonts.collection.family_name(family) {
                    let name = name.to_owned();
                    if !engine.added.contains(&name) {
                        engine.added.push(name);
                    }
                }
            }
            engine.added_data.push(blob.clone());
        }
        engine
    }

    /// The bytes of every font added with `add_font`.
    pub fn added_fonts(&self) -> Vec<Vec<u8>> {
        self.added_data.iter().map(|blob| blob.data().to_vec()).collect()
    }

    /// Grows with every font added and with the system's fonts loaded: what was shaped before may shape to other
    /// glyphs after.
    pub fn fonts_revision(&self) -> usize {
        self.added_data.len() + usize::from(self.system)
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

    pub fn uses_system_fonts(&self) -> bool {
        self.system
    }

    /// Adds the fonts in `data` (a TTF, OTF or collection); their families are tried for characters the theme's family
    /// lacks, before anything else. Returns the family names added. Shaped text cached so far is dropped.
    pub fn add_font(&mut self, data: Vec<u8>) -> Result<Vec<String>, FontError> {
        let blob = Blob::new(Arc::new(data));
        let registered = self.fonts.collection.register_fonts(blob.clone(), None);
        let mut names = Vec::new();
        for (family, _) in registered {
            if let Some(name) = self.fonts.collection.family_name(family) {
                let name = name.to_owned();
                if !self.added.contains(&name) && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        if names.is_empty() {
            return Err(FontError::NoFont);
        }
        self.added.extend(names.iter().cloned());
        self.added_data.push(blob);
        self.shaped.clear();
        self.widths.clear();
        self.carets.clear();
        self.places.clear();
        self.placed.clear();
        self.elided.clear();
        self.based.clear();
        self.last = None;
        Ok(names)
    }

    pub fn family_names(&mut self) -> Vec<String> {
        self.fonts.collection.family_names().map(str::to_owned).collect()
    }
}
