use std::sync::Arc;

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
#[cfg(any(feature = "cpu", feature = "glow"))]
use crate::painter::Painter;
#[cfg(feature = "cpu")]
use crate::soft::SoftPainter;
use crate::{
    identity::Identity,
    options::{Renderer, ShellError, WindowMode},
    render::{Link, Made, Reporter},
};

/// The window as its own thread sees it: the painter is behind `link`.
pub(crate) struct Gfx {
    pub window: Arc<Window>,
    pub link: Link,
    /// The surface's size in pixels.
    pub size: (u32, u32),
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

/// What a window drawn by the CPU renderer or by glow needs besides the window.
pub(crate) struct Soft {
    pub text: SharedText,
    pub threaded: bool,
    pub proxy: Reporter,
    pub attempts: Vec<Attempt>,
    pub drawing: &'static str,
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
            return Self::soft(
                display,
                window,
                Soft {
                    text,
                    threaded,
                    proxy,
                    attempts: Vec::new(),
                    drawing: "the CPU reference renderer, as asked (Renderer::Cpu or ZELAZO_RENDERER=cpu)",
                },
            );
        }
        #[cfg(not(feature = "glow"))]
        if matches!(renderer, Renderer::Glow | Renderer::CpuGl) {
            return Err(GpuError::NoAdapter(not_built("glow")).into());
        }
        #[cfg(feature = "glow")]
        if matches!(renderer, Renderer::Glow | Renderer::CpuGl) && threaded {
            return Self::glow_on_render_thread(window, text, renderer == Renderer::Glow, proxy);
        }
        #[cfg(feature = "glow")]
        if matches!(renderer, Renderer::Glow | Renderer::CpuGl) {
            let on_gpu = renderer == Renderer::Glow;
            let (painter, attempts) = GlowPainter::new(&window, &text, on_gpu);
            let Some(painter) = painter else {
                let tried: Vec<String> = attempts.iter().map(describe_attempt).collect();
                return Err(GpuError::NoAdapter(tried.join("; ")).into());
            };
            let drawing = if on_gpu {
                "the GPU, the display list drawn by glow (OpenGL), as asked (Renderer::Glow or ZELAZO_RENDERER=glow)"
            } else {
                "the CPU reference renderer, its changes uploaded to an OpenGL texture by glow, as asked \
                 (Renderer::CpuGl or ZELAZO_RENDERER=cpu-gl)"
            };
            let soft = Soft {
                text,
                threaded,
                proxy,
                attempts,
                drawing,
            };
            return Self::glow(window, painter, soft, on_gpu);
        }
        Self::wgpu_or_glow(
            display,
            window,
            renderer,
            Soft {
                text,
                threaded,
                proxy,
                attempts: Vec::new(),
                drawing: "",
            },
        )
    }

    #[cfg(not(feature = "wgpu"))]
    fn wgpu_or_glow(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        renderer: Renderer,
        mut soft: Soft,
    ) -> Result<Self, ShellError> {
        if renderer == Renderer::Gpu {
            return Err(GpuError::NoAdapter(not_built("wgpu")).into());
        }
        soft.drawing =
            "the CPU reference renderer: this build has no wgpu, and glow could not be used (the tries above)";
        Self::glow_or_soft(display, window, soft)
    }

    /// Where wgpu cannot draw the window: OpenGL through glow, and the CPU renderer where that cannot either.
    #[cfg(feature = "glow")]
    #[cfg_attr(
        all(target_family = "wasm", feature = "wgpu"),
        expect(dead_code, reason = "a canvas that wgpu took cannot change to glow")
    )]
    pub(crate) fn glow_or_soft(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        mut soft: Soft,
    ) -> Result<Self, ShellError> {
        let (painter, tried) = GlowPainter::new(&window, &soft.text, true);
        soft.attempts.extend(tried);
        match painter {
            Some(painter) => {
                soft.drawing = "the GPU, the display list drawn by glow (OpenGL): wgpu could not be used";
                Self::glow(window, painter, soft, true)
            }
            None => Self::soft(display, window, soft),
        }
    }

    #[cfg(not(feature = "glow"))]
    #[cfg_attr(
        all(target_family = "wasm", feature = "wgpu"),
        expect(dead_code, reason = "a canvas that wgpu took cannot show the CPU frame")
    )]
    pub(crate) fn glow_or_soft(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        soft: Soft,
    ) -> Result<Self, ShellError> {
        Self::soft(display, window, soft)
    }

    /// Glow as asked, its context and programs made on the render thread while this one builds the first frame.
    #[cfg(feature = "glow")]
    fn glow_on_render_thread(
        window: Arc<Window>,
        text: SharedText,
        on_gpu: bool,
        proxy: Reporter,
    ) -> Result<Self, ShellError> {
        let shared = Arc::clone(&window);
        let make = move || {
            let (painter, attempts) = GlowPainter::new(&shared, &text, on_gpu);
            let backend = painter
                .as_ref()
                .map(|painter| format!("{}, an EGL window surface", painter.describe()));
            let device = painter.as_ref().map_or_default(GlowPainter::render_device);
            let made = Made {
                attempts,
                backend,
                device,
            };
            (painter.map(|painter| Painter::Glow(Box::new(painter))), made)
        };
        let actual = window.inner_size();
        let (link, made) = Link::making(Box::new(make), proxy)?;
        Ok(Self {
            window,
            link,
            size: (actual.width, actual.height),
            on_gpu,
            attempts: Vec::new(),
            drawing: if on_gpu {
                "the GPU, the display list drawn by glow (OpenGL), as asked (Renderer::Glow or ZELAZO_RENDERER=glow)"
            } else {
                "the CPU reference renderer, its changes uploaded to an OpenGL texture by glow, as asked \
                 (Renderer::CpuGl or ZELAZO_RENDERER=cpu-gl)"
            },
            backend: String::new(),
            device: RenderDevice::default(),
            ready: false,
            made: Some(made),
            drawn_media: None,
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            web_made: None,
        })
    }

    #[cfg(feature = "glow")]
    fn glow(window: Arc<Window>, painter: GlowPainter, soft: Soft, on_gpu: bool) -> Result<Self, ShellError> {
        let backend = format!("{}, an EGL window surface", painter.describe());
        let device = painter.render_device();
        let actual = window.inner_size();
        Ok(Self {
            window,
            link: Link::new(Painter::Glow(Box::new(painter)), soft.threaded, soft.proxy)?,
            size: (actual.width, actual.height),
            on_gpu,
            attempts: soft.attempts,
            drawing: soft.drawing,
            backend,
            device,
            ready: true,
            made: None,
            drawn_media: None,
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            web_made: None,
        })
    }

    #[cfg(feature = "cpu")]
    fn soft(display: OwnedDisplayHandle, window: Arc<Window>, soft: Soft) -> Result<Self, ShellError> {
        let Soft {
            text,
            threaded,
            proxy,
            attempts,
            drawing,
        } = soft;
        let painter = SoftPainter::new(display, Arc::clone(&window), text)?;
        let actual = window.inner_size();
        Ok(Self {
            window,
            link: Link::new(Painter::Soft(Box::new(painter)), threaded, proxy)?,
            size: (actual.width, actual.height),
            on_gpu: false,
            attempts,
            drawing,
            backend: "softbuffer, the window's own pixel buffer".to_owned(),
            device: cpu_device(),
            ready: true,
            made: None,
            drawn_media: None,
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            web_made: None,
        })
    }

    #[cfg(not(feature = "cpu"))]
    fn soft(_display: OwnedDisplayHandle, _window: Arc<Window>, soft: Soft) -> Result<Self, ShellError> {
        let Soft { attempts, .. } = soft;
        let mut tried: Vec<String> = attempts.iter().map(describe_attempt).collect();
        tried.push(not_built("cpu"));
        Err(GpuError::NoAdapter(tried.join("; ")).into())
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

/// Why a renderer that was asked for cannot be had.
#[cfg(not(all(feature = "wgpu", feature = "glow", feature = "cpu")))]
fn not_built(feature: &str) -> String {
    format!("this build has no {feature} renderer (the cargo feature `{feature}` of zelazo-shell)")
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
