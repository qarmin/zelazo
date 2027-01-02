//! What a window is opened with, and how opening or running it fails.

use std::{path::PathBuf, time::Duration};

use zelazo_gpu::GpuError;
use zelazo_test::HarnessError;

use crate::{control::Control, platform::PlatformKind};

#[derive(Debug, thiserror::Error)]
pub enum ShellError {
    #[error("the window system cannot be used: {0}")]
    EventLoop(String),
    #[error("the window cannot be created: {0}")]
    Window(String),
    #[error(transparent)]
    Gpu(#[from] GpuError),
    #[error("the frame cannot be painted: {0}")]
    Paint(#[from] HarnessError),
    #[error("the control channel cannot be opened: {0}")]
    Control(#[from] std::io::Error),
    #[error("the render thread cannot go on: {0}")]
    RenderThread(String),
}

/// What draws the window when it opens. One that fails later gives way to another (a reset driver, a lost device), so
/// the application goes on; `W-RENDER-006` tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// wgpu, then glow where wgpu finds no adapter it can use, then the CPU renderer (also when the surface only
    /// offers formats the GPU pass cannot use), skipping what the build has not (the cargo features `wgpu` and
    /// `glow`); `ZELAZO_RENDERER` picks one of them, and the startup report says what draws and why.
    #[default]
    Auto,
    /// The display list drawn by wgpu; opening the window fails when no graphics adapter can be used.
    Gpu,
    /// The display list drawn by glow (through EGL on Linux and the BSDs, WGL on Windows: OpenGL ES 3.0, OpenGL 3.3,
    /// or OpenGL ES 2.0 where there is nothing newer, on Windows 3.3 first; `ZELAZO_GL_API=gles3|gl|gles2` picks
    /// one), for devices whose driver wgpu cannot use; opening the window fails when no such context can be made.
    Glow,
    /// The frame of the reference CPU renderer, written into the window's pixel buffer: pixel for pixel what screenshots show.
    Cpu,
    /// The frame of the reference CPU renderer, its changed regions uploaded to an OpenGL texture (glow)
    /// and shown from there: the reference's pixels, and the compositor gets a GPU buffer instead of a pixel buffer it
    /// copies whole on every frame (weston's g2d renderer on i.MX does).
    CpuGl,
}

impl Renderer {
    /// `Auto` settled by the environment: `ZELAZO_RENDERER=cpu`, `cpu-gl`, `gpu` (or `wgpu`) or `glow`.
    pub(crate) fn resolved(self) -> Self {
        let wanted = wanted_name();
        match self {
            Self::Auto => wanted.as_deref().and_then(Self::named).unwrap_or(self),
            choice => choice,
        }
    }

    fn named(name: &str) -> Option<Self> {
        match name {
            "cpu" => Some(Self::Cpu),
            "cpu-gl" => Some(Self::CpuGl),
            "gpu" | "wgpu" => Some(Self::Gpu),
            "glow" => Some(Self::Glow),
            _ => None,
        }
    }
}

/// `ZELAZO_RENDERER`; in a page the `renderer` of its address (`?renderer=cpu`), which has no environment.
fn wanted_name() -> Option<String> {
    #[cfg(target_family = "wasm")]
    {
        let search = web_sys::window()?.location().search().ok()?;
        search
            .trim_start_matches('?')
            .split('&')
            .find_map(|pair| pair.strip_prefix("renderer="))
            .map(str::to_owned)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        std::env::var("ZELAZO_RENDERER").ok()
    }
}

/// Where glow keeps the programs it linked, so the next start loads them instead of compiling: a weak GPU's driver
/// takes hundreds of milliseconds per program. `ZELAZO_GL_PROGRAM_CACHE=0` turns it off and any other value is the
/// directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GlProgramCache {
    /// `zelazo/gl-programs` in the user's cache directory (`XDG_CACHE_HOME`, else `~/.cache`; on Windows
    /// `%LOCALAPPDATA%`); off without one.
    #[default]
    User,
    Off,
    At(PathBuf),
}

impl GlProgramCache {
    /// The directory, with the environment's word over the application's.
    #[cfg(feature = "glow")]
    pub(crate) fn directory(&self) -> Option<PathBuf> {
        let chosen = match std::env::var_os("ZELAZO_GL_PROGRAM_CACHE") {
            Some(value) if value == "0" || value == "off" => Self::Off,
            Some(value) if !value.is_empty() => Self::At(PathBuf::from(value)),
            _ => self.clone(),
        };
        match chosen {
            Self::User => Some(user_cache()?.join("zelazo").join("gl-programs")),
            Self::Off => None,
            Self::At(directory) => Some(directory),
        }
    }
}

#[cfg(all(feature = "glow", windows))]
fn user_cache() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

#[cfg(all(feature = "glow", not(windows)))]
fn user_cache() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache"));
    std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(home)
}

zelazo_ir::named_enum! {
    /// What the window is to the desktop it opens on.
    #[derive(Default)]
    pub enum WindowMode: "window mode" {
        /// A window the user can resize.
        #[default]
        Resizable => "resizable",
        /// A window of the size it was opened with.
        Fixed => "fixed",
        /// The size it was opened with and nothing around it: no title bar, no border.
        Borderless => "borderless",
        /// The whole screen, whatever size the window asked for: a device with one application.
        Fullscreen => "fullscreen",
    }
}

/// A frame (or messages that brought none) that held the window for longer than `threshold` is handed to `report`, with
/// the stage to blame, a sentence and a hint: for an application that keeps a log of its own.
#[derive(Clone, Copy, Debug)]
pub struct SlowFrameWatch {
    pub threshold: Duration,
    pub report: fn(&zelazo_test::SlowFrame),
}

#[derive(Clone, Debug, Default)]
pub struct WindowOptions {
    pub title: String,
    pub mode: WindowMode,
    /// One unit of layout is one pixel of the screen whatever scale the display reports: a device whose design is
    /// in the pixels of its panel.
    pub unscaled: bool,
    /// Serve the control protocol next to the window; without it `ZELAZO_CONTROL` serves it on the Unix socket or loopback port
    /// (`127.0.0.1:7878`) it names.
    pub control: Option<Control>,
    pub renderer: Renderer,
    /// The way to the system (the clipboard): the desktop's, or one of this process for an agent.
    pub platform: PlatformKind,
    /// Whether and how fast the text caret blinks; `ZELAZO_CARET_BLINK=0` makes it steady whatever this says.
    pub caret_blink: CaretBlink,
    pub wheel_step: WheelStep,
    pub middle_scroll: MiddleScroll,
    /// The application's clock stands from the start and only control requests move it (`window {clock_frozen}`
    /// lets it run): pictures of a moving screen are reproducible. `ZELAZO_CLOCK=frozen` does the same.
    pub frozen_clock: bool,
    /// What animates by itself stands from the start (`ViewCx::still`; `window {still}` changes it):
    /// `ZELAZO_STILL=1` does the same.
    pub still: bool,
    /// Every frame is also laid out and built from scratch and compared with the incremental one, as in tests; a
    /// difference is `E-APP-005` in the frame's diagnostics and a warning in the log. Costs a frame from scratch
    /// each time. `ZELAZO_CHECK_MEMORY=1` does the same.
    pub check_memory: bool,
    /// Start with the debug overlay shown; F12 and `ZELAZO_DEBUG_OVERLAY=1` turn it on as well.
    pub debug_overlay: bool,
    /// Log every finger event with what is hovered, pressed and scrolled afterwards (to stderr); `ZELAZO_TRACE_INPUT=1`
    /// does the same.
    pub trace_input: bool,
    /// Paint and present on the window's thread instead of a render thread; `ZELAZO_RENDER_THREAD=0` does the same.
    pub single_thread: bool,
    /// The application's own fonts (embedded, files, directories), tried for characters the theme's font lacks: CJK,
    /// icons, a machine whose system has no such font. `ZELAZO_FONTS` (paths separated like `PATH`) adds more.
    pub fonts: Vec<crate::FontSource>,
    /// Only the bundled fonts, as in tests and screenshots; `ZELAZO_SYSTEM_FONTS=0` does the same. By default the
    /// system's fonts draw what the bundled ones lack (CJK, symbols), loaded when a frame first has such a text.
    pub bundled_fonts_only: bool,
    /// Loads the system's fonts when the window opens instead of when a text first needs them (`ZELAZO_SYSTEM_FONTS=1`
    /// does the same): the scan of every installed font then never falls on a later frame.
    pub system_fonts_at_start: bool,
    /// No AccessKit adapter for the window, so no connection to the accessibility bus and none of its code run: a
    /// device without a screen reader keeps that memory (2.6 MiB of a large application on an i.MX6).
    /// `ZELAZO_ACCESSIBILITY=0` does the same; a build without the cargo feature `accessibility` has none anyway.
    pub no_accessibility: bool,
    pub gl_program_cache: GlProgramCache,
    /// At most this many frames a second: what changes faster (a scrolled list, input at the rate of the device)
    /// is shown less often and costs a weak CPU less. `ZELAZO_MAX_FPS=N` does the same and wins. `None` draws every
    /// frame the display takes: at most one each nine tenths of the monitor's refresh interval, also where a present
    /// does not wait for the display; `0` lifts that too.
    pub max_frame_rate: Option<u32>,
    /// Video frames drawn by the CPU renderer (`Renderer::Cpu`, `CpuGl`) are scaled by nearest pixels instead of
    /// bilinear sampling: on 32-bit Arm, where `vello_cpu` has no SIMD level (`EXTERNAL_DEPS.md` `vello_cpu`), bilinear sampling
    /// of a camera at window size is slow (about a second a frame with the rasterizer used before, to be measured again). `ZELAZO_CPU_VIDEO=nearest|bilinear` does the same and wins. The GPU renderers always sample
    /// bilinearly.
    pub cpu_video_nearest: bool,
    /// The CPU renderer rasterizes with the best SIMD level of the machine (AVX2, AVX-512, NEON) instead of the
    /// reference level: faster, but a few edge pixels differ by one level from the reference frames. For a window
    /// that compares pixels with nothing. `ZELAZO_CPU_SIMD=fastest|reference` does the same and wins.
    pub cpu_simd_fastest: bool,
    /// Gets the startup report (its lines and whether the start failed) instead of the `log` crate: for an
    /// application whose logger keeps only its own modules' info lines.
    pub startup_report: Option<fn(&[String], bool)>,
    /// Gets every frame slower than the threshold. Without it the window logs frames with more than 250 ms of work, one
    /// line in five seconds at most; `ZELAZO_SLOW_FRAME=ms` sets the threshold and logs each, `0` logs none.
    pub slow_frame: Option<SlowFrameWatch>,
    /// Writes every message and every frame of the window into this file, a JSON line each, with the slowest told in
    /// full, and a summary into `FILE.txt` when the window closes: a stutter a user saw is explained afterwards. The
    /// file holds what the messages carry, so what was typed too. `ZELAZO_SESSION=FILE` does the same and wins.
    pub session_file: Option<PathBuf>,
    /// Logs (at info level) one line about the frames shown since the last one, this often: their count, the late
    /// ones and the cost of each stage; for a device whose frames cannot be watched from outside.
    pub frame_summary: Option<Duration>,
    /// A theme file the window loads again whenever it changes on disk (`--theme brand.toml`): a theme is tried out
    /// in the running application. A file that fails to load leaves the theme as it was and logs the problems.
    pub theme_file: Option<PathBuf>,
    /// The application draws the title bar and borders of its main window itself (`zelazo_widgets::window_frame`
    /// where `ViewCx::window_frame` says so) when the system draws none: on a Wayland compositor without server-side
    /// decorations (GNOME, weston) the window then opens without the frame winit would draw. `ZELAZO_OWN_DECORATIONS=1`
    /// makes it draw them everywhere, `0` never.
    pub own_decorations: bool,
    /// Opens the window maximized (a resizable window; the size asked for is what it returns to).
    pub maximized: bool,
    /// Ctrl + and Ctrl - leave the zoom alone and reach the application like other keys (Ctrl 0 too).
    pub no_zoom_keys: bool,
    /// The icon of the title bar and the taskbar (Windows, X11 and desktops that read it; Wayland takes it from the
    /// desktop file that `app_id` names). Without it a window on Windows shows the icon `zelazo-build` put into the
    /// executable, which has a picture for every display scale.
    pub icon: Option<crate::WindowIcon>,
    /// The Wayland `app_id` and the X11 class and instance a desktop file and the taskbar match the window on.
    pub app_id: Option<String>,
    /// The name notifications (`Task::notify`) carry; without it `app_id`, else `zelazo`.
    pub app_name: Option<String>,
    /// The smallest size a user can resize the window to, in units of layout (pixels with `unscaled`); a `Fixed`
    /// window is held at its size whatever this says.
    pub min_size: Option<(u32, u32)>,
    /// Where the window opens, in units of layout (pixels with `unscaled`) from the top left of the desktop: the
    /// place an application saved when it closed (`WindowPlacement` of `App::on_close`; its size and `maximized` go
    /// back the same way). A place no monitor shows any more is left out, and a Wayland compositor decides the place
    /// itself and ignores it.
    pub position: Option<(i32, i32)>,
    /// The monitor the window opens on, by its index in the system's list (the primary one is usually first); `position`
    /// is then from that monitor's top left. An index past the list leaves the choice to the desktop. Only the main
    /// window; a Wayland compositor ignores it like `position`.
    pub monitor: Option<usize>,
}

/// Whether and how fast the text caret blinks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaretBlink {
    /// As the user set it in the system (Windows, macOS, GNOME through the portal with the feature
    /// `system-preferences`), and where the system does not say it, [`crate::BLINK_MS`].
    #[default]
    System,
    /// On for this long, then off for as long. Zero is steady.
    Every(Duration),
    /// Always lit: a window compared with screenshots, or a user who asked for no blinking.
    Steady,
}

impl CaretBlink {
    /// The half period in milliseconds, `None` for a caret that does not blink.
    pub(crate) fn half_period_ms(self) -> Option<u64> {
        match self {
            Self::Every(period) => u64::try_from(period.as_millis()).ok().filter(|ms| *ms > 0),
            Self::System => Some(crate::blink::BLINK_MS),
            Self::Steady => None,
        }
    }
}

/// Whether a press of the middle button over what scrolls, where nothing else takes it, makes that follow the pointer.
/// `ZELAZO_MIDDLE_SCROLL` (`1` or `0`) goes before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MiddleScroll {
    /// On Windows only, whose programs do so; on Linux that button pastes, on macOS it has no habit.
    #[default]
    System,
    On,
    Off,
}

/// How far one notch of a mouse wheel scrolls, in units of layout: 40 by default (egui's step; Slint and iced take
/// 60). A wheel that reports pixels scrolls by those instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelStep(f32);

impl WheelStep {
    pub const DEFAULT: Self = Self(40.0);

    /// `None` for a step that is not a positive finite number.
    pub fn new(units: f32) -> Option<Self> {
        (units.is_finite() && units > 0.0).then_some(Self(units))
    }

    pub fn units(self) -> f32 {
        self.0
    }
}

impl Default for WheelStep {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl WindowOptions {
    /// A font compiled into the binary: `options.font_bytes(include_bytes!("NotoSansCJK.ttc"))`.
    #[must_use]
    pub fn font_bytes(mut self, data: &'static [u8]) -> Self {
        self.fonts.push(crate::FontSource::Bytes(data));
        self
    }

    /// A font file read when the window opens.
    #[must_use]
    pub fn font_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.fonts.push(crate::FontSource::File(path.into()));
        self
    }

    /// Every font file of a directory.
    #[must_use]
    pub fn font_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.fonts.push(crate::FontSource::Dir(path.into()));
        self
    }

    /// The caret blink the window starts with: what the options say unless `ZELAZO_CARET_BLINK=0`.
    pub(crate) fn caret_blink(&self) -> CaretBlink {
        if std::env::var("ZELAZO_CARET_BLINK").as_deref() == Ok("0") {
            CaretBlink::Steady
        } else {
            self.caret_blink
        }
    }

    pub(crate) fn middle_scrolls(&self) -> bool {
        match (std::env::var("ZELAZO_MIDDLE_SCROLL").as_deref(), self.middle_scroll) {
            (Ok("1"), _) => true,
            (Ok("0"), _) | (_, MiddleScroll::Off) => false,
            (_, MiddleScroll::On) => true,
            (_, MiddleScroll::System) => cfg!(windows),
        }
    }

    pub(crate) fn cpu_video_scaling(&self) -> zelazo_raster_cpu::VideoScaling {
        let nearest = match std::env::var("ZELAZO_CPU_VIDEO").as_deref() {
            Ok("nearest") => true,
            Ok("bilinear") => false,
            _ => self.cpu_video_nearest,
        };
        if nearest {
            zelazo_raster_cpu::VideoScaling::Nearest
        } else {
            zelazo_raster_cpu::VideoScaling::Bilinear
        }
    }

    pub(crate) fn cpu_simd(&self) -> zelazo_raster_cpu::SimdLevel {
        simd_from(std::env::var("ZELAZO_CPU_SIMD").ok().as_deref(), self.cpu_simd_fastest)
    }

    /// Where the control protocol is served: the options' choice, else `ZELAZO_CONTROL`, so an agent can drive any
    /// application's window, also one that has no command line option for it.
    pub(crate) fn control(&self) -> std::io::Result<Option<Control>> {
        control_from(self.control.clone(), std::env::var_os("ZELAZO_CONTROL"))
    }

    pub(crate) fn max_frame_rate(&self) -> Option<u32> {
        match std::env::var("ZELAZO_MAX_FPS") {
            Ok(rate) => rate.parse().ok(),
            Err(_) => self.max_frame_rate,
        }
    }

    pub(crate) fn session_file(&self) -> Option<PathBuf> {
        let asked = std::env::var_os(crate::session_file::SESSION_ENV).filter(|path| !path.is_empty());
        asked.map(PathBuf::from).or_else(|| self.session_file.clone())
    }

    /// Pixels of the screen per unit of layout, given what the display reports.
    pub(crate) fn scale_of(&self, reported: f64) -> f32 {
        if self.unscaled { 1.0 } else { reported as f32 }
    }
}

/// Whether every frame's GPU time is measured, not only the frames that show the debug overlay: `ZELAZO_GPU_TIME=1`.
/// A time query is not free everywhere: on the i.MX6's Vivante driver it took the CPU of a scrolled list from 43% to
/// 72% of a core.
#[cfg(any(feature = "wgpu", feature = "glow"))]
pub(crate) fn gpu_time_always() -> bool {
    static ALWAYS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ALWAYS.get_or_init(|| std::env::var("ZELAZO_GPU_TIME").as_deref() == Ok("1"))
}

fn control_from(chosen: Option<Control>, env: Option<std::ffi::OsString>) -> std::io::Result<Option<Control>> {
    if chosen.is_some() {
        return Ok(chosen);
    }
    let Some(env) = env.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    zelazo_protocol::Endpoint::parse(&env)
        .map(|endpoint| Some(Control::Socket(endpoint)))
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("ZELAZO_CONTROL: {error}")))
}

fn simd_from(env: Option<&str>, fastest: bool) -> zelazo_raster_cpu::SimdLevel {
    use zelazo_raster_cpu::SimdLevel;
    let fastest = match env {
        Some("fastest") => true,
        Some("reference") => false,
        _ => fastest,
    };
    if fastest {
        SimdLevel::Fastest
    } else {
        SimdLevel::Reference
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_simd_level_comes_from_the_environment_unless_it_says_nothing_known() {
        use zelazo_raster_cpu::SimdLevel;
        assert_eq!(simd_from(None, false), SimdLevel::Reference);
        assert_eq!(simd_from(None, true), SimdLevel::Fastest);
        assert_eq!(simd_from(Some("fastest"), false), SimdLevel::Fastest);
        assert_eq!(simd_from(Some("reference"), true), SimdLevel::Reference);
        assert_eq!(simd_from(Some("avx"), true), SimdLevel::Fastest);
    }

    #[test]
    fn the_control_socket_comes_from_the_environment_unless_the_options_chose() {
        let env = Some(std::ffi::OsString::from("/tmp/app.sock"));
        let socket = Control::Socket(zelazo_protocol::Endpoint::Unix(PathBuf::from("/tmp/app.sock")));
        assert_eq!(control_from(None, env.clone()).unwrap(), Some(socket));
        let port = Some(std::ffi::OsString::from("127.0.0.1:7878"));
        let tcp = Control::Socket(zelazo_protocol::Endpoint::Tcp(([127, 0, 0, 1], 7878).into()));
        assert_eq!(control_from(None, port).unwrap(), Some(tcp));
        assert_eq!(control_from(Some(Control::Stdio), env).unwrap(), Some(Control::Stdio));
        assert_eq!(control_from(None, Some(std::ffi::OsString::new())).unwrap(), None);
        assert_eq!(control_from(None, None).unwrap(), None);
        let open = control_from(None, Some(std::ffi::OsString::from("0.0.0.0:7878"))).unwrap_err();
        assert!(open.to_string().contains("only on this machine"), "{open}");
    }

    #[test]
    fn a_caret_blink_of_zero_is_steady_and_a_wheel_step_must_be_positive() {
        assert_eq!(CaretBlink::default().half_period_ms(), Some(530));
        assert_eq!(
            CaretBlink::Every(Duration::from_millis(400)).half_period_ms(),
            Some(400)
        );
        assert_eq!(CaretBlink::Every(Duration::ZERO).half_period_ms(), None);
        assert_eq!(CaretBlink::Steady.half_period_ms(), None);
        assert_eq!(WheelStep::default().units(), 40.0);
        assert_eq!(WheelStep::new(60.0).map(WheelStep::units), Some(60.0));
        assert!(WheelStep::new(0.0).is_none() && WheelStep::new(f32::NAN).is_none());
    }
}
