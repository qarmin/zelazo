use std::path::Path;

use glutin::{
    api::egl::{device::Device, display::Display},
    config::ConfigSurfaceTypes,
    context::NotCurrentGlContext,
    display::GlDisplay,
    surface::{PbufferSurface, SurfaceAttributesBuilder},
};

use super::{
    api, config, describe, functions,
    platform::{GpuOf, PossiblyCurrentContext, Surface},
    reset::{ResetStatus, create_context},
    text, whole,
};
use crate::{
    error::GpuError,
    gl::{DmaBufImporter, GlLevel},
};

/// An OpenGL context without a window, current on the thread that made it for as long as it lives: one per thread.
pub struct GlHeadless {
    gl: glow::Context,
    level: GlLevel,
    description: String,
    device: GpuOf,
    reset: Option<ResetStatus>,
    _context: PossiblyCurrentContext,
    _surface: Surface<PbufferSurface>,
}

impl GlHeadless {
    /// The first level the first EGL device gives a context of; a software device (llvmpipe) is enough.
    pub fn new() -> Result<Self, GpuError> {
        let mut errors = Vec::new();
        for level in GlLevel::ALL {
            match Self::with_window(level, (1, 1)) {
                Ok(made) => return Ok(made),
                Err(error) => errors.push(error.to_string()),
            }
        }
        Err(GpuError::NoAdapter(errors.join("; ")))
    }

    /// A context of `level` with an offscreen buffer of `size` pixels standing in for the window
    /// (`GlTarget::window`).
    pub fn with_window(level: GlLevel, size: (u32, u32)) -> Result<Self, GpuError> {
        let devices = Device::query_devices().map_err(|error| GpuError::NoAdapter(error.to_string()))?;
        let mut errors = Vec::new();
        for device in devices {
            match Self::on(&device, size, level) {
                Ok(made) => return Ok(made),
                Err(error) => errors.push(format!("{}: {error}", level.name())),
            }
        }
        if errors.is_empty() {
            errors.push("EGL lists no device".to_owned());
        }
        Err(GpuError::NoAdapter(errors.join("; ")))
    }

    fn on(device: &Device, size: (u32, u32), level: GlLevel) -> Result<Self, String> {
        let (api, context_api) = api(level);
        // SAFETY: no display handle is passed, so there is nothing to keep alive.
        let display = unsafe { Display::with_device(device, None) }.map_err(text)?;
        let config = config(&display, api, ConfigSurfaceTypes::PBUFFER, None)?;
        // SAFETY: there is no window.
        let context = unsafe { create_context(&display, &config, context_api, None) }?;
        let attributes = SurfaceAttributesBuilder::<PbufferSurface>::new().build(whole(size.0), whole(size.1));
        // SAFETY: a pbuffer needs nothing from the caller.
        let surface = unsafe { display.create_pbuffer_surface(&config, &attributes) }.map_err(text)?;
        let context = context.make_current(&surface).map_err(text)?;
        let gl = functions(&display, level);
        Ok(Self {
            description: describe(&gl),
            device: GpuOf::of(&display, &gl),
            reset: ResetStatus::of(&display, level, &gl),
            gl,
            level,
            _context: context,
            _surface: surface,
        })
    }

    pub const fn gl(&self) -> &glow::Context {
        &self.gl
    }

    /// What the context was asked to be; the driver may give a newer one, which is then used as this.
    pub const fn level(&self) -> GlLevel {
        self.level
    }

    /// As `GlWindow::tells_resets`.
    pub const fn tells_resets(&self) -> bool {
        self.reset.is_some()
    }

    /// As `GlWindow::check_reset`.
    pub fn check_reset(&self) -> Result<(), GpuError> {
        self.reset.map_or(Ok(()), ResetStatus::check)
    }

    /// What imports a decoder's DMA-BUF frames into this context; `None` where EGL or the driver cannot.
    pub const fn dma_buf_importer(&self) -> Option<DmaBufImporter> {
        self.device.importer
    }

    /// The DRM render node of the GPU the context draws on, where EGL tells it.
    pub fn render_node(&self) -> Option<&Path> {
        self.device.render_node.as_deref()
    }

    /// Version, renderer and vendor, for logs.
    pub fn describe(&self) -> &str {
        &self.description
    }
}
