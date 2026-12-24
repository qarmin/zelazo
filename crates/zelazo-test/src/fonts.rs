use std::sync::Arc;

use zelazo_raster_cpu::CpuRenderer;
use zelazo_text::{FontError, SharedText, TextEngine};

use crate::{
    cause::Reason,
    harness::{EngineMetrics, HarnessCore, SHARED_TEXT},
};

impl HarnessCore {
    /// Measures, shapes and paints with `text` from now on (a window gives it the system's fonts); the next frame is
    /// laid out and painted from scratch.
    pub fn set_text_engine(&mut self, text: SharedText) {
        self.runtime.set_text_metrics(Arc::new(EngineMetrics(text.clone())));
        self.renderer = CpuRenderer::new(text.clone());
        self.text = text;
        self.fonts_revision += 1;
        self.rendered = None;
        self.dirty.add(Reason::Settings);
    }

    /// The application's own font (TTF, OTF or a collection), tried for characters the theme's font lacks: CJK, icons.
    /// The harness gets an engine of its own first, so other harnesses of the process keep the bundled fonts.
    pub fn add_font(&mut self, data: Vec<u8>) -> Result<Vec<String>, FontError> {
        if self.text.same_engine(&SHARED_TEXT) {
            self.set_text_engine(self.text.private_copy());
        }
        let names = self.text.with(|engine| engine.add_font(data))?;
        self.fonts_revision += 1;
        self.rendered = None;
        self.dirty.add(Reason::Settings);
        Ok(names)
    }

    #[must_use]
    pub fn font(mut self, data: Vec<u8>) -> Self {
        // A builder cannot return the error; a font that does not load shows as W-RENDER-004 on what it was for.
        drop(self.add_font(data));
        self
    }

    /// Loads the system's fonts into this harness's engine only when a frame first shows a text whose characters
    /// the bundled and added fonts lack, and then draws that frame again with them: a window whose texts never lack
    /// one never pays for the scan of every installed font. The harness gets an engine of its own.
    pub fn system_fonts_when_missing(&mut self) {
        if self.text.same_engine(&SHARED_TEXT) {
            self.set_text_engine(self.text.private_copy());
        }
        self.system_fonts_when_missing = true;
    }

    /// The system's fonts were loaded because a frame lacked glyphs (see `system_fonts_when_missing`).
    pub fn loaded_system_fonts(&self) -> bool {
        self.loaded_system_fonts
    }

    /// When the frame being built lacks glyphs and the system's fonts are wanted for that: loads them; true when the
    /// frame is to be built again.
    pub(crate) fn load_system_fonts_for_missing(&mut self) -> bool {
        if !std::mem::take(&mut self.system_fonts_when_missing) || !self.text.with(TextEngine::load_system_fonts) {
            return false;
        }
        self.loaded_system_fonts = true;
        self.fonts_revision += 1;
        self.rendered = None;
        self.dirty.add(Reason::Settings);
        true
    }
}
