use std::sync::Arc;

use web_time::Instant;
use winit::{
    dpi::{LogicalSize, PhysicalSize, Size},
    event_loop::{ActiveEventLoop, OwnedDisplayHandle},
    window::{Fullscreen, Theme, Window},
};
use zelazo_gpu::{Attempt, GpuError};
use zelazo_text::SharedText;
use zelazo_video::RenderDevice;

#[cfg(feature = "glow")]
use crate::glow::GlowPainter;
#[cfg(feature = "cpu")]
use crate::soft::SoftPainter;
use crate::{
    fallback::Drawer,
    identity::Identity,
    options::{Renderer, ShellError, WindowMode},
    painter::Painter,
    render::{Link, Made, Reporter},
};

/// The window as its own thread sees it: the painter is behind `link`.
pub(crate) struct Gfx {
    pub window: Arc<Window>,
    pub display: OwnedDisplayHandle,
    pub link: Link,
    pub reporter: Reporter,
    /// The surface's size in pixels.
    pub size: (u32, u32),
    pub drawer: Drawer,
    pub made_at: Instant,
    /// What draws would show nothing in this window, as far as is known (`Gpu::blank_window`).
    pub blank: bool,
    /// The display list is drawn on the GPU; otherwise the window shows the frame of the CPU renderer.
    pub on_gpu: bool,
    /// Every backend tried before the one used, and that one, with the adapter or the error.
    pub attempts: Vec<Attempt>,
    /// What draws the frames, and why.
    pub drawing: &'static str,
    /// Backend, adapter and surface format.
    pub backend: String,
    /// What draws the window's video, handed to the application's `Videos` once the painter is made.
    pub device: RenderDevice,
    /// The painter is made; false while the render thread makes it (`attempts` and `backend` come with it).
    pub ready: bool,
    /// What the render thread made, until the window has read it.
    pub made: Option<std::sync::mpsc::Receiver<Made>>,
    /// The pictures and video frames of the last display list sent to the GPU, for the reference it is compared with.
    pub drawn_media: Option<Arc<crate::frame::Media>>,
    /// Where the page's task leaves the painter it made, until the window has taken it (`web_gpu.rs`).
    #[cfg(all(target_family = "wasm", feature = "wgpu"))]
    pub web_made: Option<crate::web_gpu::Slot>,
}

/// What a painter needs besides the window, and the tries before it.
#[derive(Clone)]
pub(crate) struct Soft {
    pub text: SharedText,
    pub threaded: bool,
    pub proxy: Reporter,
    pub attempts: Vec<Attempt>,
    pub drawing: &'static str,
}

impl Soft {
    /// The tries, with one more that gave no painter.
    pub(crate) fn failed(mut self, what: &str, error: String) -> Vec<Attempt> {
        self.attempts.push(Attempt {
            backend: what.to_owned(),
            outcome: Err(error),
        });
        self.attempts
    }

    #[cfg(not(all(feature = "wgpu", feature = "glow", feature = "cpu")))]
    fn not_built(self, feature: &str) -> Vec<Attempt> {
        let error = format!("this build has no such renderer (the cargo feature `{feature}` of zelazo-shell)");
        self.failed(feature, error)
    }
}

/// What draws a window, as it says of itself.
pub(crate) struct Drawn {
    pub drawer: Drawer,
    pub on_gpu: bool,
    pub attempts: Vec<Attempt>,
    pub drawing: &'static str,
    pub backend: String,
    pub device: RenderDevice,
}

/// How a window is to be opened.
pub(crate) struct Opening<'a> {
    pub title: &'a str,
    /// In units of layout: on a display with a scale the window gets that many times more pixels.
    pub size: (u32, u32),
    pub mode: WindowMode,
    /// The size is in pixels of the screen, not in units of layout.
    pub unscaled: bool,
    pub renderer: Renderer,
    pub text: SharedText,
    pub threaded: bool,
    pub proxy: Reporter,
    pub identity: Identity<'a>,
    /// The view draws the title bar and borders, so the system draws none.
    pub own_decorations: bool,
}

impl Gfx {
    pub fn new(event_loop: &ActiveEventLoop, opening: Opening<'_>) -> Result<Self, ShellError> {
        let Opening {
            title,
            size,
            mode,
            unscaled,
            renderer,
            text,
            threaded,
            proxy,
            identity,
            own_decorations,
        } = opening;
        let inner: Size = if unscaled {
            PhysicalSize::new(size.0, size.1).into()
        } else {
            LogicalSize::new(size.0, size.1).into()
        };
        let decorated = matches!(mode, WindowMode::Resizable | WindowMode::Fixed) && !own_decorations;
        let attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(inner)
            // An X11 window manager refuses to make a window of fixed size fill the screen.
            .with_resizable(matches!(mode, WindowMode::Resizable | WindowMode::Fullscreen))
            .with_decorations(decorated)
            // A theme of no consequence for a frame that stays hidden: without one, winit's Wayland frame waits up to
            // 100 ms for the desktop portal to say whether the user prefers dark, and a device has no portal.
            .with_theme((!decorated).then_some(Theme::Dark))
            .with_fullscreen((mode == WindowMode::Fullscreen).then_some(Fullscreen::Borderless(None)))
            // Shown once the accessibility adapter is attached, which has to happen first.
            .with_visible(false);
        let attributes = identity.apply(attributes);
        #[cfg(windows)]
        let has_icon = attributes.window_icon.is_some();
        #[cfg(target_family = "wasm")]
        let attributes = winit::platform::web::WindowAttributesExtWebSys::with_append(attributes, true);
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|error| ShellError::Window(error.to_string()))?,
        );
        #[cfg(windows)]
        if !has_icon {
            crate::exe_icon::show(&window, window.scale_factor());
        }
        if matches!(mode, WindowMode::Fixed | WindowMode::Borderless) {
            hold_size(&window, inner);
        }
        let display = event_loop.owned_display_handle();
        let renderer = renderer.resolved();
        if renderer == Renderer::Cpu {
            return Self::by_cpu(
                &display,
                &window,
                Soft {
                    text,
                    threaded,
                    proxy,
                    attempts: Vec::new(),
                    drawing: "the CPU reference renderer, as asked (Renderer::Cpu or ZELAZO_RENDERER=cpu)",
                },
            )
            .map_err(|attempts| none_drew(&attempts));
        }
        #[cfg(feature = "glow")]
        if matches!(renderer, Renderer::Glow | Renderer::CpuGl) && threaded && !cfg!(windows) {
            return Self::glow_on_render_thread(display, window, text, renderer == Renderer::Glow, proxy);
        }
        if matches!(renderer, Renderer::Glow | Renderer::CpuGl) {
            let on_gpu = renderer == Renderer::Glow;
            let soft = Soft {
                text,
                threaded,
                proxy,
                attempts: Vec::new(),
                drawing: as_asked(on_gpu),
            };
            return Self::by_glow(&display, &window, soft, on_gpu).map_err(|attempts| none_drew(&attempts));
        }
        Self::wgpu_or_glow(
            &display,
            &window,
            renderer,
            Soft {
                text,
                threaded,
                proxy,
                attempts: Vec::new(),
                drawing: "the CPU reference renderer: no graphics adapter could be used (the tries above)",
            },
        )
    }

    /// The window drawn by wgpu: the first backend of the plan with an adapter, else glow, else the CPU renderer.
    fn wgpu_or_glow(
        display: &OwnedDisplayHandle,
        window: &Arc<Window>,
        renderer: Renderer,
        mut soft: Soft,
    ) -> Result<Self, ShellError> {
        let attempts = match Self::by_wgpu(display, window, soft.clone(), false) {
            Ok(gfx) if renderer == Renderer::Auto && gfx.blank => {
                soft.drawing = "the CPU reference renderer: wgpu's GL surface stays blank on Vivante GPUs \
                                (ZELAZO_RENDERER=gpu uses it anyway) and glow could not be used (the tries above)";
                gfx.attempts
            }
            Ok(gfx) => return Ok(gfx),
            Err(attempts) => attempts,
        };
        if renderer == Renderer::Gpu {
            return Err(none_drew(&attempts));
        }
        soft.attempts = attempts;
        let glow = Soft {
            drawing: "the GPU, the display list drawn by glow (OpenGL): wgpu could not be used",
            ..soft.clone()
        };
        soft.attempts = match Self::by_glow(display, window, glow, true) {
            Ok(gfx) => return Ok(gfx),
            Err(attempts) => attempts,
        };
        Self::by_cpu(display, window, soft).map_err(|attempts| none_drew(&attempts))
    }

    #[cfg(not(feature = "wgpu"))]
    pub(crate) fn by_wgpu(
        _display: &OwnedDisplayHandle,
        _window: &Arc<Window>,
        soft: Soft,
        _software: bool,
    ) -> Result<Self, Vec<Attempt>> {
        Err(soft.not_built("wgpu"))
    }

    /// Glow as asked, its context and programs made on the render thread while this one builds the first frame. Not on
    /// Windows, where winit hands the window's handle only to the window's own thread.
    #[cfg(feature = "glow")]
    fn glow_on_render_thread(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        text: SharedText,
        on_gpu: bool,
        proxy: Reporter,
    ) -> Result<Self, ShellError> {
        let shared = Arc::clone(&window);
        let make = move || {
            let (painter, attempts) = GlowPainter::new(&shared, &text, on_gpu);
            let backend = painter.as_ref().map(GlowPainter::describe);
            let device = painter.as_ref().map_or_default(GlowPainter::render_device);
            let made = Made {
                attempts,
                backend,
                device,
            };
            (painter.map(|painter| Painter::Glow(Box::new(painter))), made)
        };
        let (link, made) = Link::making(Box::new(make), proxy.clone())?;
        let drawn = Drawn {
            drawer: if on_gpu { Drawer::Glow } else { Drawer::CpuGl },
            on_gpu,
            attempts: Vec::new(),
            drawing: as_asked(on_gpu),
            backend: String::new(),
            device: RenderDevice::default(),
        };
        let mut gfx = Self::of(display, window, link, proxy, drawn);
        gfx.ready = false;
        gfx.made = Some(made);
        Ok(gfx)
    }

    /// The window drawn with OpenGL through glow: the display list, or (not `on_gpu`) the CPU renderer's frame.
    #[cfg(feature = "glow")]
    pub(crate) fn by_glow(
        display: &OwnedDisplayHandle,
        window: &Arc<Window>,
        mut soft: Soft,
        on_gpu: bool,
    ) -> Result<Self, Vec<Attempt>> {
        let (painter, tried) = GlowPainter::new(window, &soft.text, on_gpu);
        soft.attempts.extend(tried);
        let Some(painter) = painter else {
            return Err(soft.attempts);
        };
        let drawn = Drawn {
            drawer: if on_gpu { Drawer::Glow } else { Drawer::CpuGl },
            on_gpu,
            attempts: Vec::new(),
            drawing: soft.drawing,
            backend: painter.describe(),
            device: painter.render_device(),
        };
        Self::painted_by(display, window, Painter::Glow(Box::new(painter)), soft, drawn)
    }

    #[cfg(not(feature = "glow"))]
    pub(crate) fn by_glow(
        _display: &OwnedDisplayHandle,
        _window: &Arc<Window>,
        soft: Soft,
        _on_gpu: bool,
    ) -> Result<Self, Vec<Attempt>> {
        Err(soft.not_built("glow"))
    }

    #[cfg(feature = "cpu")]
    pub(crate) fn by_cpu(display: &OwnedDisplayHandle, window: &Arc<Window>, soft: Soft) -> Result<Self, Vec<Attempt>> {
        let painter = match SoftPainter::new(display.clone(), Arc::clone(window), soft.text.clone()) {
            Ok(painter) => painter,
            Err(error) => return Err(soft.failed("the window's pixel buffer", error.to_string())),
        };
        let drawn = Drawn {
            drawer: Drawer::Cpu,
            on_gpu: false,
            attempts: Vec::new(),
            drawing: soft.drawing,
            backend: "softbuffer, the window's own pixel buffer".to_owned(),
            device: cpu_device(),
        };
        Self::painted_by(display, window, Painter::Soft(Box::new(painter)), soft, drawn)
    }

    #[cfg(not(feature = "cpu"))]
    pub(crate) fn by_cpu(
        _display: &OwnedDisplayHandle,
        _window: &Arc<Window>,
        soft: Soft,
    ) -> Result<Self, Vec<Attempt>> {
        Err(soft.not_built("cpu"))
    }

    /// `painter` on its thread, if `soft` wants one; the tries of `soft` are those of the window.
    pub(crate) fn painted_by(
        display: &OwnedDisplayHandle,
        window: &Arc<Window>,
        painter: Painter,
        soft: Soft,
        mut drawn: Drawn,
    ) -> Result<Self, Vec<Attempt>> {
        let link = match Link::new(painter, soft.threaded, soft.proxy.clone()) {
            Ok(link) => link,
            Err(error) => return Err(soft.failed("the render thread", error.to_string())),
        };
        drawn.attempts = soft.attempts;
        Ok(Self::of(display.clone(), Arc::clone(window), link, soft.proxy, drawn))
    }

    pub(crate) fn of(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        link: Link,
        reporter: Reporter,
        drawn: Drawn,
    ) -> Self {
        let actual = window.inner_size();
        Self {
            window,
            display,
            link,
            reporter,
            size: (actual.width, actual.height),
            drawer: drawn.drawer,
            made_at: Instant::now(),
            on_gpu: drawn.on_gpu,
            attempts: drawn.attempts,
            drawing: drawn.drawing,
            backend: drawn.backend,
            device: drawn.device,
            blank: false,
            ready: true,
            made: None,
            drawn_media: None,
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            web_made: None,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), ShellError> {
        self.size = (width, height);
        self.link.resize(width, height)
    }
}

#[cfg(any(feature = "cpu", feature = "wgpu"))]
pub(crate) fn cpu_device() -> RenderDevice {
    RenderDevice {
        description: "the CPU reference renderer".to_owned(),
        ..RenderDevice::default()
    }
}

fn none_drew(attempts: &[Attempt]) -> ShellError {
    let tried: Vec<String> = attempts.iter().map(describe_attempt).collect();
    GpuError::NoAdapter(tried.join("; ")).into()
}

fn as_asked(on_gpu: bool) -> &'static str {
    if on_gpu {
        "the GPU, the display list drawn by glow (OpenGL), as asked (Renderer::Glow or ZELAZO_RENDERER=glow)"
    } else {
        "the CPU reference renderer, its changes uploaded to an OpenGL texture by glow, as asked \
         (Renderer::CpuGl or ZELAZO_RENDERER=cpu-gl)"
    }
}

/// "Vulkan: no adapter ..." or "GL: AMD Radeon (OpenGL)".
pub fn describe_attempt(attempt: &Attempt) -> String {
    match &attempt.outcome {
        Ok(adapter) => format!("{}: {adapter}", attempt.backend),
        Err(error) => format!("{}: failed, {error}", attempt.backend),
    }
}

/// Asks again for the size after the window exists. On Wayland winit fits the first size into the bounds the
/// compositor suggests (the work area less the title bar), so a window taller than that comes out shorter and its
/// fixed layout is cut at the bottom; an explicit request after creation is not fitted (eframe does the same).
pub(crate) fn hold_size(window: &Window, inner: Size) {
    window.set_min_inner_size(Some(inner));
    window.set_max_inner_size(Some(inner));
    // `Some` only says the size will come with a later `Resized`, which is handled like any other.
    let _ = window.request_inner_size(inner);
}
