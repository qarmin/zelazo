//! Contexts without a window come from EGL devices only; elsewhere the type exists and making one always fails.

use std::convert::Infallible;

use crate::{
    error::GpuError,
    gl::{DmaBufImporter, GlLevel},
};

const REASON: &str = "OpenGL without a window goes through EGL, which only Linux and the BSDs have";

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

    pub fn dma_buf_importer(&self) -> Option<DmaBufImporter> {
        match self.never {}
    }

    pub fn render_node(&self) -> Option<&std::path::Path> {
        match self.never {}
    }
}
