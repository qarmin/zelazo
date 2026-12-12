//! OpenGL contexts through EGL: one that presents to a window and one without a window, for tests and screenshots.

use std::ffi::CStr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread::ThreadId;

use glow::HasContext;
use glutin::api::egl::config::Config;
use glutin::api::egl::context::{NotCurrentContext, PossiblyCurrentContext};
use glutin::api::egl::device::Device;
use glutin::api::egl::display::Display;
use glutin::api::egl::surface::Surface;
use glutin::config::{Api, ConfigSurfaceTypes, ConfigTemplateBuilder, GlConfig};
use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentGlContext, Version};
use glutin::display::{AsRawDisplay, GetDisplayExtensions, GlDisplay, RawDisplay};
use glutin::surface::{GlSurface, PbufferSurface, Rect, SurfaceAttributesBuilder, WindowSurface};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};

use super::{DmaBufImporter, GlLevel};
use crate::error::GpuError;
use crate::rects::PixelRect;

/// What EGL is asked for to get a context of `level`.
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
        .min_by_key(|config| {
            (
                config.num_samples(),
                config.alpha_size(),
                config.depth_size(),
                config.stencil_size(),
            )
        })
        .ok_or_else(|| "no framebuffer configuration fits".to_owned())
}

fn functions(display: &Display, level: GlLevel) -> glow::Context {
    // OpenGL ES 2.0 has program binaries only as an extension, whose functions take the same arguments.
    let extension = |name: &CStr| match name.to_bytes() {
        b"glGetProgramBinary" => Some(c"glGetProgramBinaryOES"),
        b"glProgramBinary" => Some(c"glProgramBinaryOES"),
        _ => None,
    };
    // SAFETY: a context of `display` is current on this thread, so the names resolve to its functions.
    unsafe {
        glow::Context::from_loader_function_cstr(|name| {
            let name = extension(name).filter(|_| level == GlLevel::Gles2).unwrap_or(name);
            display.get_proc_address(name)
        })
    }
}

/// What the context needs to import DMA-BUFs and where its GPU is, read while it is current.
#[derive(Clone, Default)]
struct GpuOf {
    importer: Option<DmaBufImporter>,
    render_node: Option<PathBuf>,
}

impl GpuOf {
    fn of(display: &Display, gl: &glow::Context) -> Self {
        // SAFETY: the context is current on this thread.
        let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) };
        let software = ["llvmpipe", "softpipe", "swrast"]
            .iter()
            .any(|name| renderer.contains(name));
        let render_node = display_render_node(display)
            .or_else(|| warmed_render_node(display))
            .or_else(|| (!software).then(only_render_node).flatten());
        let importer = match display.raw_display() {
            RawDisplay::Egl(raw) => {
                let extensions = display.extensions();
                // SAFETY: the display is initialized and kept by the context made of it, which the importer is used
                // with; the names resolve on it, and that context is current on this thread.
                unsafe {
                    DmaBufImporter::new(
                        raw,
                        &|name| extensions.contains(name),
                        &|name| display.get_proc_address(name),
                        gl,
                    )
                }
            }
            #[expect(unreachable_patterns, reason = "other platforms of glutin are not built")]
            _ => None,
        };
        Self { importer, render_node }
    }
}

/// The DRM render node of the device behind `display`. Not glutin's `Display::device`: it asserts on a display
/// without a device (Mesa on Xvfb), which panics a debug build (`TO_REPORT.md` EN-13).
fn display_render_node(display: &Display) -> Option<PathBuf> {
    const EGL_EXTENSIONS: i32 = 0x3055;
    const EGL_DEVICE_EXT: i32 = 0x322C;
    const EGL_DRM_RENDER_NODE_FILE_EXT: i32 = 0x3377;
    let RawDisplay::Egl(raw) = display.raw_display();
    let egl = display.egl();
    // SAFETY: EGL_EXTENSIONS of no display gives the client extensions as a static string or null.
    let client = unsafe { egl.QueryString(std::ptr::null(), EGL_EXTENSIONS) };
    if client.is_null() {
        return None;
    }
    // SAFETY: not null, so a static NUL-terminated string.
    let client = unsafe { CStr::from_ptr(client) }.to_string_lossy();
    let has = |name: &str| client.split_ascii_whitespace().any(|extension| extension == name);
    if !(has("EGL_EXT_device_query") || has("EGL_EXT_device_base")) {
        return None;
    }
    let mut device: isize = 0;
    // SAFETY: the display is initialized, the extension that defines the function is there, and `device` is written.
    let queried = unsafe { egl.QueryDisplayAttribEXT(raw, EGL_DEVICE_EXT, &raw mut device) };
    if queried == 0 || device == 0 {
        return None;
    }
    // SAFETY: a device of this display; the string is static or null.
    let node = unsafe { egl.QueryDeviceStringEXT(device as *const _, EGL_DRM_RENDER_NODE_FILE_EXT) };
    if node.is_null() {
        return None;
    }
    // SAFETY: not null, so a NUL-terminated string that lives as long as the device.
    let node = unsafe { CStr::from_ptr(node) };
    Some(PathBuf::from(node.to_string_lossy().into_owned()))
}

/// The render node `warm_up` read from the same EGL display, before getting it again made Mesa forget its device
/// (`TO_REPORT.md` EN-15).
fn warmed_render_node(display: &Display) -> Option<PathBuf> {
    let RawDisplay::Egl(raw) = display.raw_display();
    WARMED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|warm| matches!(warm.display.raw_display(), RawDisplay::Egl(warmed) if warmed == raw))
        .and_then(|warm| warm.render_node.clone())
}

/// The render node of the only GPU EGL lists, for a hardware context whose display names no device, as one that
/// another library got again (`TO_REPORT.md` EN-15). With more than one GPU the node stays unknown.
fn only_render_node() -> Option<PathBuf> {
    let mut nodes = Device::query_devices()
        .ok()?
        .filter_map(|device| device.drm_render_device_node_path());
    let node = nodes.next()?;
    nodes.next().is_none().then(|| node.to_path_buf())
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

/// An EGL display `warm_up` initialized, with the handle it was made from: kept for the life of the process, since
/// dropping the last reference to one may terminate it.
struct Warm {
    display: Display,
    /// Read right away: Mesa answers `EGL_DEVICE_EXT` with no device once the display is gotten again.
    render_node: Option<PathBuf>,
    _native: Box<dyn Send>,
}
static WARMED: Mutex<Vec<Warm>> = Mutex::new(Vec::new());
/// Warm-ups started and not finished: a context waits for them rather than ask EGL for the display meanwhile.
#[expect(clippy::mutex_atomic, reason = "a context waits for it on the condvar")]
static WARMING: Mutex<usize> = Mutex::new(0);
static WARMED_ONE: Condvar = Condvar::new();

fn wait_for_warm_up() {
    let mut running = WARMING.lock().unwrap_or_else(PoisonError::into_inner);
    while *running > 0 {
        running = WARMED_ONE.wait(running).unwrap_or_else(PoisonError::into_inner);
    }
}

fn warmed() {
    let mut running = WARMING.lock().unwrap_or_else(PoisonError::into_inner);
    *running = running.saturating_sub(1);
    WARMED_ONE.notify_all();
}

/// Loads EGL and the driver and initializes the EGL display of `display` on another thread. On a weak device that
/// takes tens of milliseconds, which the application's first view and layout can use: `GlWindow::new` later gets
/// the same, already initialized display (EGL hands out one per native display), or waits for this to finish.
pub fn warm_up<D: HasDisplayHandle + Send + 'static>(display: D) {
    *WARMING.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    // Without the thread the window's context starts EGL itself, as it would anyway.
    let spawned = std::thread::Builder::new()
        .name("zelazo-egl-warm-up".to_owned())
        .spawn(move || {
            if let Ok(handle) = display.display_handle().map(|handle| handle.as_raw()) {
                // SAFETY: the handle is of `display`, which is kept with the EGL display made from it.
                if let Ok(egl) = unsafe { Display::new(handle) } {
                    let warm = Warm {
                        render_node: display_render_node(&egl),
                        display: egl,
                        _native: Box::new(display),
                    };
                    WARMED.lock().unwrap_or_else(PoisonError::into_inner).push(warm);
                }
            }
            warmed();
            // The thread stays: when it ends, Vivante's EGL (i.MX6) gives a thread other than the main one no
            // display any more, and the render thread makes its context with this display.
            loop {
                std::thread::park();
            }
        });
    if spawned.is_err() {
        warmed();
    }
}

enum Binding {
    Parked(NotCurrentContext),
    Current(PossiblyCurrentContext, ThreadId),
    /// Making it current or releasing it failed; the context is gone.
    Lost,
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
    // Dropped last: the surface is made of it.
    window: W,
}

// SAFETY: a context that is current is bound to its thread, and `make_current` refuses any other thread until `park`
// released it on the first; the function table in `gl` is plain addresses, and what remains is `Send` by itself.
unsafe impl<W: Send> Send for GlWindow<W> {}

impl<W: HasWindowHandle + HasDisplayHandle> GlWindow<W> {
    /// A context of `level` for `window`, whose surface is `size` pixels.
    pub fn new(window: W, size: (u32, u32), level: GlLevel) -> Result<Self, GpuError> {
        let (gl, context, surface, device) = Self::parts(&window, size, level).map_err(GpuError::Gl)?;
        Ok(Self {
            description: describe(&gl),
            device,
            gl,
            level,
            binding: Binding::Current(context, std::thread::current().id()),
            surface,
            size,
            window,
        })
    }

    fn parts(
        window: &W,
        size: (u32, u32),
        level: GlLevel,
    ) -> Result<(glow::Context, PossiblyCurrentContext, Surface<WindowSurface>, GpuOf), String> {
        let (api, context_api) = api(level);
        wait_for_warm_up();
        let raw_display = window.display_handle().map_err(text)?.as_raw();
        let raw_window = window.window_handle().map_err(text)?.as_raw();
        // SAFETY: the handle is of the display `window` lives on, and the window is kept as long as what is made here.
        let display = unsafe { Display::new(raw_display) }.map_err(text)?;
        let config = config(&display, api, ConfigSurfaceTypes::WINDOW, Some(raw_window))?;
        let attributes = ContextAttributesBuilder::new()
            .with_context_api(context_api)
            .build(Some(raw_window));
        // SAFETY: as above, the window outlives the context.
        let context = unsafe { display.create_context(&config, &attributes) }.map_err(text)?;
        // A back buffer to draw into, never the single buffer that Vivante's EGL leaves unattached.
        let attributes = SurfaceAttributesBuilder::<WindowSurface>::new()
            .with_single_buffer(false)
            .build(raw_window, whole(size.0), whole(size.1));
        // SAFETY: as above, the window outlives the surface (the field order of `GlWindow`).
        let surface = unsafe { display.create_window_surface(&config, &attributes) }.map_err(text)?;
        let context = context.make_current(&surface).map_err(text)?;
        let gl = functions(&display, level);
        let device = GpuOf::of(&display, &gl);
        Ok((gl, context, surface, device))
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
                self.binding = Binding::Current(context, thread);
                if thread == here {
                    Ok(())
                } else {
                    Err(GpuError::Gl("the context is current on another thread".to_owned()))
                }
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

    /// What imports a decoder's DMA-BUF frames into this context; `None` where EGL or the driver cannot.
    pub const fn dma_buf_importer(&self) -> Option<DmaBufImporter> {
        self.device.importer
    }

    /// The DRM render node of the GPU the context draws on, where EGL tells it.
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
        let height = self.size.1;
        let shown = match damage {
            Some(regions) if !regions.is_empty() => {
                // EGL counts rows from the bottom.
                let rects: Vec<Rect> = regions
                    .iter()
                    .map(|region| {
                        let bottom = height.saturating_sub(region.y.saturating_add(region.height));
                        let side = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
                        Rect::new(side(region.x), side(bottom), side(region.width), side(region.height))
                    })
                    .collect();
                self.surface.swap_buffers_with_damage(context, &rects)
            }
            _ => self.surface.swap_buffers(context),
        };
        shown.map_err(|error| GpuError::Surface(error.to_string()))
    }
}

/// An OpenGL context without a window, current on the thread that made it for as long as it lives: one per thread.
pub struct GlHeadless {
    gl: glow::Context,
    level: GlLevel,
    description: String,
    device: GpuOf,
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
        let attributes = ContextAttributesBuilder::new()
            .with_context_api(context_api)
            .build(None);
        // SAFETY: the attributes name no window.
        let context = unsafe { display.create_context(&config, &attributes) }.map_err(text)?;
        let attributes = SurfaceAttributesBuilder::<PbufferSurface>::new().build(whole(size.0), whole(size.1));
        // SAFETY: a pbuffer needs nothing from the caller.
        let surface = unsafe { display.create_pbuffer_surface(&config, &attributes) }.map_err(text)?;
        let context = context.make_current(&surface).map_err(text)?;
        let gl = functions(&display, level);
        Ok(Self {
            description: describe(&gl),
            device: GpuOf::of(&display, &gl),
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
