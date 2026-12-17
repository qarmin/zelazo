//! Where there is no EGL to make a context with: the types exist, and making one always fails.

use std::{convert::Infallible, marker::PhantomData};

use super::GlLevel;
use crate::{error::GpuError, rects::PixelRect};

const REASON: &str = "OpenGL through EGL is used only on Linux and the BSDs";

/// Nothing to start where there is no EGL.
pub fn warm_up<D>(_display: D) {}

pub struct GlWindow<W> {
    never: Infallible,
    window: PhantomData<W>,
}

#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "the signatures of the EGL window, so the callers compile the same on every system"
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

pub struct GlHeadless {
    never: Infallible,
}

impl GlHeadless {
    pub fn new() -> Result<Self, GpuError> {
        Err(GpuError::NoAdapter(REASON.to_owned()))
    }

    pub fn with_window(_level: GlLevel, _size: (u32, u32)) -> Result<Self, GpuError> {
        Self::new()
    }

    pub fn level(&self) -> GlLevel {
        match self.never {}
    }

    pub fn gl(&self) -> &glow::Context {
        match self.never {}
    }

    pub fn describe(&self) -> &str {
        match self.never {}
    }

    pub fn dma_buf_importer(&self) -> Option<super::DmaBufImporter> {
        match self.never {}
    }

    pub fn render_node(&self) -> Option<&std::path::Path> {
        match self.never {}
    }
}
