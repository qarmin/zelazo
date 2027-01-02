//! The OpenGL context that presents to a window, made through EGL on Linux and the BSDs and through WGL on Windows; the
//! two are `platform`, and `headless` has the one without a window, for tests and screenshots.

use std::{num::NonZeroU32, path::Path, thread::ThreadId};

use glow::HasContext;
use glutin::{
    config::{Api, ConfigSurfaceTypes, ConfigTemplateBuilder},
    context::{ContextApi, NotCurrentGlContext, PossiblyCurrentGlContext, Version},
    display::GlDisplay,
    surface::{GlSurface, SurfaceAttributesBuilder, WindowSurface},
};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};

use super::{DmaBufImporter, GlLevel};
use crate::{error::GpuError, rects::PixelRect};

#[cfg(not(windows))]
mod egl;
#[cfg(windows)]
mod wgl;

mod reset;

#[cfg(not(windows))]
mod headless;
#[cfg(windows)]
#[path = "context/no_headless.rs"]
mod headless;

#[cfg(not(windows))]
use self::egl as platform;
#[cfg(windows)]
use self::wgl as platform;
pub use self::{
    headless::GlHeadless,
    platform::{PLATFORM_API, warm_up},
};
use self::{
    platform::{Config, Display, GpuOf, NotCurrentContext, PossiblyCurrentContext, Surface},
    reset::{ResetStatus, create_context},
};

/// What the platform is asked for to get a context of `level`.
fn api(level: GlLevel) -> (Api, ContextApi) {
    match level {
        GlLevel::Gles3 => (Api::GLES3, ContextApi::Gles(Some(Version::new(3, 0)))),
        GlLevel::Desktop => (Api::OPENGL, ContextApi::OpenGl(Some(Version::new(3, 3)))),
        GlLevel::Gles2 => (Api::GLES2, ContextApi::Gles(Some(Version::new(2, 0)))),
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The plainest config that draws `api` on such a surface: no multisampling, and no alpha, depth or stencil where
/// one without them exists (a window with alpha would let the desktop show through).
fn config(
    display: &Display,
    api: Api,
    surfaces: ConfigSurfaceTypes,
    window: Option<RawWindowHandle>,
) -> Result<Config, String> {
    let mut template = ConfigTemplateBuilder::new()
        .with_api(api)
        .with_surface_type(surfaces)
        .with_alpha_size(0)
        .with_depth_size(0)
        .with_stencil_size(0);
    if let Some(window) = window {
        template = template.compatible_with_native_window(window);
    }
    // SAFETY: the window handle in the template, when there is one, belongs to a window the caller keeps alive.
    let configs = unsafe { display.find_configs(template.build()) }.map_err(text)?;
    configs
        .min_by_key(platform::rank)
        .ok_or_else(|| "no framebuffer configuration fits".to_owned())
}

fn functions(display: &Display, level: GlLevel) -> glow::Context {
    // SAFETY: a context of `display` is current on this thread, so the names resolve to its functions.
    unsafe { glow::Context::from_loader_function_cstr(|name| platform::proc_address(display, level, name)) }
}

/// Version, renderer and vendor as the driver names them.
fn describe(gl: &glow::Context) -> String {
    // SAFETY: the context was made current on this thread just before.
    let (version, renderer, vendor) = unsafe {
        (
            gl.get_parameter_string(glow::VERSION),
            gl.get_parameter_string(glow::RENDERER),
            gl.get_parameter_string(glow::VENDOR),
        )
    };
    format!("{version} on {renderer} ({vendor})")
}

fn whole(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap_or(NonZeroU32::MIN)
}

enum Binding {
    Parked(NotCurrentContext),
    Current(PossiblyCurrentContext, ThreadId),
    /// Making it current or releasing it failed; the context is gone.
    Lost,
}

/// What a context for a window is made of.
struct Parts {
    gl: glow::Context,
    context: PossiblyCurrentContext,
    surface: Surface<WindowSurface>,
    device: GpuOf,
    reset: Option<ResetStatus>,
}

/// An OpenGL context that presents to a window. It is made current on the thread that creates it; `park` releases
/// it there, and the next `make_current` binds it to the thread that calls, which is how it moves to a render thread.
pub struct GlWindow<W> {
    gl: glow::Context,
    level: GlLevel,
    binding: Binding,
    surface: Surface<WindowSurface>,
    size: (u32, u32),
    description: String,
    device: GpuOf,
    /// `None` when the context cannot tell that the GPU was reset.
    reset: Option<ResetStatus>,
    // Dropped last: the surface is made of it.
    window: W,
}

// SAFETY: a context that is current is bound to its thread, and `make_current` refuses any other thread until `park`
// released it on the first; the function table in `gl` is plain addresses, and what remains is `Send` by itself.
#[expect(clippy::non_send_fields_in_send_ty, reason = "see the comment above")]
unsafe impl<W: Send> Send for GlWindow<W> {}

impl<W: HasWindowHandle + HasDisplayHandle> GlWindow<W> {
    /// A context of `level` for `window`, whose surface is `size` pixels.
    pub fn new(window: W, size: (u32, u32), level: GlLevel) -> Result<Self, GpuError> {
        let Parts {
            gl,
            context,
            surface,
            device,
            reset,
        } = Self::parts(&window, size, level).map_err(GpuError::Gl)?;
        Ok(Self {
            description: describe(&gl),
            device,
            reset,
            gl,
            level,
            binding: Binding::Current(context, std::thread::current().id()),
            surface,
            size,
            window,
        })
    }

    fn parts(window: &W, size: (u32, u32), level: GlLevel) -> Result<Parts, String> {
        let (api, context_api) = api(level);
        let raw_display = window.display_handle().map_err(text)?.as_raw();
        let raw_window = window.window_handle().map_err(text)?.as_raw();
        // SAFETY: the handles are of `window` and the display it lives on, and the window is kept as long as what is
        // made here.
        let display = unsafe { platform::open(raw_display, raw_window) }?;
        let config = config(&display, api, ConfigSurfaceTypes::WINDOW, Some(raw_window))?;
        // SAFETY: as above, the window outlives the context.
        let context = unsafe { create_context(&display, &config, context_api, Some(raw_window)) }?;
        // A back buffer to draw into, never the single buffer that Vivante's EGL leaves unattached.
        let attributes = SurfaceAttributesBuilder::<WindowSurface>::new()
            .with_single_buffer(false)
            .build(raw_window, whole(size.0), whole(size.1));
        // SAFETY: as above, the window outlives the surface (the field order of `GlWindow`).
        let surface = unsafe { display.create_window_surface(&config, &attributes) }.map_err(text)?;
        let context = context.make_current(&surface).map_err(text)?;
        platform::pace(&surface, &context);
        let gl = functions(&display, level);
        Ok(Parts {
            device: GpuOf::of(&display, &gl),
            reset: ResetStatus::of(&display, level, &gl),
            gl,
            context,
            surface,
        })
    }
}

impl<W> GlWindow<W> {
    /// Binds the context to the calling thread, unless it already is; fails when another thread holds it.
    pub fn make_current(&mut self) -> Result<(), GpuError> {
        let here = std::thread::current().id();
        match std::mem::replace(&mut self.binding, Binding::Lost) {
            Binding::Parked(context) => {
                let context = context
                    .make_current(&self.surface)
                    .map_err(|error| GpuError::Gl(error.to_string()))?;
                self.binding = Binding::Current(context, here);
                Ok(())
            }
            Binding::Current(context, thread) => {
                // Another window of this thread may have made its own context current since.
                let bound = if thread != here {
                    Err(GpuError::Gl("the context is current on another thread".to_owned()))
                } else if context.is_current() {
                    Ok(())
                } else {
                    context
                        .make_current(&self.surface)
                        .map_err(|error| GpuError::Gl(error.to_string()))
                };
                self.binding = Binding::Current(context, thread);
                bound
            }
            Binding::Lost => Err(GpuError::Gl("the context was lost".to_owned())),
        }
    }

    /// Releases the context from the calling thread, so that another one can take it with `make_current`.
    pub fn park(&mut self) -> Result<(), GpuError> {
        let here = std::thread::current().id();
        match std::mem::replace(&mut self.binding, Binding::Lost) {
            Binding::Current(context, thread) if thread == here => {
                let context = context
                    .make_not_current()
                    .map_err(|error| GpuError::Gl(error.to_string()))?;
                self.binding = Binding::Parked(context);
                Ok(())
            }
            Binding::Current(context, thread) => {
                self.binding = Binding::Current(context, thread);
                Err(GpuError::Gl("the context is current on another thread".to_owned()))
            }
            other => {
                self.binding = other;
                Ok(())
            }
        }
    }

    /// The functions of the context; they may be called only after `make_current` on this thread.
    pub const fn gl(&self) -> &glow::Context {
        &self.gl
    }

    /// What the context was asked to be; the driver may give a newer one, which is then used as this.
    pub const fn level(&self) -> GlLevel {
        self.level
    }

    pub const fn window(&self) -> &W {
        &self.window
    }

    pub const fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Version, renderer and vendor, for logs and `stats`.
    pub fn describe(&self) -> &str {
        &self.description
    }

    /// Whether `check_reset` can tell that the GPU was reset.
    pub const fn tells_resets(&self) -> bool {
        self.reset.is_some()
    }

    /// An error when the GPU was reset since the context was made: what it drew is gone and it draws no more. The
    /// context must be current on this thread.
    pub fn check_reset(&self) -> Result<(), GpuError> {
        self.current()?;
        self.reset.map_or(Ok(()), ResetStatus::check)
    }

    /// What imports a decoder's DMA-BUF frames into this context; `None` where the platform or the driver cannot.
    pub const fn dma_buf_importer(&self) -> Option<DmaBufImporter> {
        self.device.importer
    }

    /// The DRM render node of the GPU the context draws on, where the platform tells it.
    pub fn render_node(&self) -> Option<&Path> {
        self.device.render_node.as_deref()
    }

    fn current(&self) -> Result<&PossiblyCurrentContext, GpuError> {
        match &self.binding {
            Binding::Current(context, thread) if *thread == std::thread::current().id() => Ok(context),
            _ => Err(GpuError::Gl("the context is not current on this thread".to_owned())),
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), GpuError> {
        self.size = (width, height);
        let context = self.current()?;
        self.surface.resize(context, whole(width), whole(height));
        Ok(())
    }

    /// How many frames ago the buffer now drawn into was shown, so 1 means it holds the last frame; 0 when its
    /// content is unknown.
    pub fn buffer_age(&self) -> u32 {
        self.surface.buffer_age()
    }

    /// Shows what was drawn. `damage` (top row first) tells the compositor which pixels differ from the last frame
    /// shown; `None` means any of them.
    pub fn present(&self, damage: Option<&[PixelRect]>) -> Result<(), GpuError> {
        let context = self.current()?;
        platform::present(&self.surface, context, self.size.1, damage)
            .map_err(|error| GpuError::Surface(error.to_string()))
    }
}
