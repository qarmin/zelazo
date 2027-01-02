use serde::{Deserialize, Serialize};

use crate::harness::HarnessCore;

zelazo_ir::named_enum! {
    /// What draws a window's frames; empty until the window exists.
    #[derive(Default, Serialize, Deserialize)]
    pub enum RenderPath: "renderer" {
        #[default]
        #[serde(rename = "")]
        NotYet => "",
        #[serde(rename = "gpu")]
        Gpu => "gpu",
        #[serde(rename = "cpu")]
        Cpu => "cpu",
    }
}

/// What a window did so far: `stats.window` and the control method `window` report it, so a test can demand that an
/// idle window presents nothing and that a frame fits in one draw call. A headless harness has none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowStats {
    pub presented_frames: u64,
    /// Frames built but not shown: a resize on its way, or a surface lost, occluded or not ready in time. A window
    /// that neither presents nor loses frames was not asked to draw.
    pub lost_frames: u64,
    /// Times what drew the window failed and another renderer or device took over (`W-RENDER-006`); `backend` says
    /// what draws now.
    #[serde(default)]
    pub replaced_renderers: u64,
    pub uploaded_bytes: u64,
    pub uploaded_regions: u64,
    /// Bytes the last presented frame sent to the GPU.
    pub last_uploaded_bytes: u64,
    /// Microseconds the last presented frame took to build and paint (view, layout, scene, CPU raster), and to
    /// upload and hand to the system; the slowest paint so far.
    pub last_paint_us: u64,
    pub last_present_us: u64,
    pub slowest_paint_us: u64,
    /// Microseconds the GPU spent on the commands of a frame (drawing, copies, the overlay), measured with timestamp
    /// queries and read back a frame or more later, and the slowest so far; `None` where the GPU cannot time them
    /// or nothing is drawn on it.
    #[serde(default)]
    pub last_gpu_us: Option<u64>,
    #[serde(default)]
    pub slowest_gpu_us: Option<u64>,
    /// Microseconds between the last two presented frames, the frame time a user sees (vsync included).
    #[serde(default)]
    pub last_interval_us: u64,
    /// Backend, adapter and surface format, once the window exists.
    pub backend: String,
    /// `gpu` when the display list is drawn on the GPU, `cpu` when the reference frame is shown.
    pub renderer: RenderPath,
    /// Frames are painted and presented on a render thread, not on the window's.
    pub render_thread: bool,
    pub debug_overlay: bool,
    pub caret_blink: bool,
    /// The application's clock does not follow the wall: only `clock`, `wait` and inputs with a time move it.
    #[serde(default)]
    pub clock_frozen: bool,
    /// The screen is kept on for the application (`App::keep_awake`) because one of its windows can be seen.
    #[serde(default)]
    pub keeps_awake: bool,
    /// What animates by itself stands (`ViewCx::still`).
    #[serde(default)]
    pub still: bool,
    /// Quads, glyph quads and draw calls of the last frame drawn on the GPU, and glyph variants in its atlas.
    pub instances: u64,
    pub glyphs: u64,
    pub draw_calls: u64,
    pub atlas_glyphs: u64,
    /// Image, video and canvas textures the GPU holds, and sources of the last frame drawn as the placeholder.
    #[serde(default)]
    pub textures: u64,
    #[serde(default)]
    pub missing_media: u64,
    /// Video frames drawn from a decoder's own GPU memory (a DMA-BUF, wgpu textures), nothing sent from RAM.
    #[serde(default)]
    pub imported_frames: u64,
    /// The system's fonts draw what the bundled ones lack; screenshots are then not the same on every machine.
    #[serde(default)]
    pub system_fonts: bool,
    /// Where `last_paint_us` went before the list reached the renderer.
    #[serde(default)]
    pub stages: Stages,
    /// The last input the window could not deliver (a press on nothing, typing with no field focused): a window has
    /// nobody to return it to, so it is kept here, shown in the debug overlay and logged at debug level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_refusal: Option<String>,
}

/// Microseconds the last frame spent in each stage on the thread that builds it. `update_us` and `view_us` are every
/// message taken and every view built since the frame before; what the checks of a checked harness cost is left out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stages {
    /// The application's `update`, with the effects that run at once (the clipboard).
    #[serde(default)]
    pub update_us: u64,
    pub view_us: u64,
    pub layout_us: u64,
    /// The display list with its animations, the diff against the last list and the checks of the frame.
    pub scene_us: u64,
    /// The system's fonts read for a character the others lack, once.
    #[serde(default)]
    pub fonts_us: u64,
    /// The CPU renderer; zero when only a GPU draws the list.
    pub raster_us: u64,
}

impl Stages {
    pub fn total_us(&self) -> u64 {
        self.update_us + self.view_us + self.layout_us + self.scene_us + self.fonts_us + self.raster_us
    }

    pub(crate) fn add(&mut self, other: Self) {
        self.update_us += other.update_us;
        self.view_us += other.view_us;
        self.layout_us += other.layout_us;
        self.scene_us += other.scene_us;
        self.fonts_us += other.fonts_us;
        self.raster_us += other.raster_us;
    }
}

/// Reads the time each stage of a frame took, one after another.
pub(crate) struct StageClock(web_time::Instant);

impl StageClock {
    pub(crate) fn start() -> Self {
        Self(web_time::Instant::now())
    }

    /// Runs `check` as if it took no time: no window does it.
    pub(crate) fn skip<T>(&mut self, check: impl FnOnce() -> T) -> T {
        let started = web_time::Instant::now();
        let checked = check();
        self.0 += started.elapsed();
        checked
    }

    pub(crate) fn lap(&mut self) -> u64 {
        let now = web_time::Instant::now();
        let spent = now.duration_since(self.0);
        self.0 = now;
        u64::try_from(spent.as_micros()).unwrap_or(u64::MAX)
    }
}

impl HarnessCore {
    /// What the stages of the last frame cost; zeros before the first one.
    pub fn stages(&self) -> Stages {
        self.stages
    }

    pub fn window_stats(&self) -> Option<&WindowStats> {
        self.window_stats.as_ref()
    }

    /// The window's numbers, created empty the first time: from then on `stats` reports them.
    pub fn window_stats_mut(&mut self) -> &mut WindowStats {
        self.window_stats.get_or_insert_with(WindowStats::default)
    }
}
