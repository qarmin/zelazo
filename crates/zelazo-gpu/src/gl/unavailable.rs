//! Where no context can be made: the types exist, and making one always fails.

use std::{convert::Infallible, marker::PhantomData};

use super::GlLevel;
use crate::{error::GpuError, rects::PixelRect};

#[path = "context/no_headless.rs"]
mod headless;
pub use self::headless::GlHeadless;

/// What would make the contexts, as the startup report names it.
pub const PLATFORM_API: &str = "nothing";

const REASON: &str = "OpenGL through glow is used only on Linux, the BSDs and Windows";

/// Nothing to start where no context can be made.
pub fn warm_up<D>(_display: D) {}

pub struct GlWindow<W> {
    never: Infallible,
    window: PhantomData<W>,
}

#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "the signatures of the real window, so the callers compile the same on every system"
)]
impl<W> GlWindow<W> {
    pub fn new(_window: W, _size: (u32, u32), _level: GlLevel) -> Result<Self, GpuError> {
        Err(GpuError::Gl(REASON.to_owned()))
    }

    pub fn level(&self) -> GlLevel {
        match self.never {}
    }

    pub fn make_current(&mut self) -> Result<(), GpuError> {
        match self.never {}
    }

    pub fn park(&mut self) -> Result<(), GpuError> {
        match self.never {}
    }

    pub fn gl(&self) -> &glow::Context {
        match self.never {}
    }

    pub fn window(&self) -> &W {
        match self.never {}
    }

    pub fn size(&self) -> (u32, u32) {
        match self.never {}
    }

    pub fn describe(&self) -> &str {
        match self.never {}
    }

    pub fn tells_resets(&self) -> bool {
        match self.never {}
    }

    pub fn check_reset(&self) -> Result<(), GpuError> {
        match self.never {}
    }

    pub fn dma_buf_importer(&self) -> Option<super::DmaBufImporter> {
        match self.never {}
    }

    pub fn render_node(&self) -> Option<&std::path::Path> {
        match self.never {}
    }

    pub fn resize(&mut self, _width: u32, _height: u32) -> Result<(), GpuError> {
        match self.never {}
    }

    pub fn buffer_age(&self) -> u32 {
        match self.never {}
    }

    pub fn present(&self, _damage: Option<&[PixelRect]>) -> Result<(), GpuError> {
        match self.never {}
    }
}
