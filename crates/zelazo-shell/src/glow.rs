use std::{path::Path, sync::Arc};

use web_time::Instant;
use winit::window::Window;
use zelazo_gpu::{
    Attempt, GpuError, PixelRect,
    gl::{
        DmaBufImporter, GlDevice, GlFramePresenter, GlLevel, GlSceneRenderer, GlTarget, GlTimer, GlWindow, PLATFORM_API,
    },
    merged_regions,
};
use zelazo_scene::NoAssets;
use zelazo_text::SharedText;
use zelazo_theme::Color;
use zelazo_video::RenderDevice;

use crate::{
    buffer_age::stale_regions,
    frame::{Content, Frame},
    painter::{MAX_SCISSORED_REGIONS, Report, Shown, micros},
};

/// Draws the display list with OpenGL (glow) into a frame texture and copies that to the window: the path for
/// devices whose driver wgpu cannot use.
pub(crate) struct GlowPainter {
    context: GlWindow<Arc<Window>>,
    frame: GlFramePresenter,
    /// Draws display lists; `None` when the frames come as pixels of the CPU renderer.
    scene: Option<GlSceneRenderer>,
    /// Draws the debug overlay over the frame; made when the overlay is first shown.
    overlay: Option<GlSceneRenderer>,
    text: SharedText,
    /// `None` when the context cannot time its commands.
    timer: Option<GlTimer>,
    size: (u32, u32),
    /// The window buffers hold whole frames only: `ZELAZO_PARTIAL_PRESENT=0`, for a driver that misreports their age.
    whole_frames: bool,
    /// The last presented frame had the debug overlay, which the next frame must cover again.
    overlaid: bool,
    /// The regions the last presented frame changed; `None` when unknown or when a buffer still holds an overlay.
    last_damage: Option<Vec<PixelRect>>,
    /// How long making the context and building the programs took, for the startup report.
    opening: String,
}

impl GlowPainter {
    /// A context for `window` with the programs built, released from this thread so the thread that paints can
    /// take it: the first level of OpenGL that gives all of that, or the one `ZELAZO_GL_API` names. Every level
    /// tried is reported, with the error of those that failed.
    pub fn new(window: &Arc<Window>, text: &SharedText, scenes: bool) -> (Option<Self>, Vec<Attempt>) {
        let only = std::env::var("ZELAZO_GL_API")
            .ok()
            .and_then(|name| GlLevel::named(&name));
        let levels = only.map_or_else(|| GlLevel::ALL.to_vec(), |level| vec![level]);
        let mut attempts = Vec::new();
        for level in levels {
            let made = Self::at(window, text, level, scenes);
            attempts.push(Attempt {
                backend: format!("{} through {PLATFORM_API}", level.name()),
                outcome: match &made {
                    Ok(painter) => Ok(format!("{} ({})", painter.context.describe(), painter.opening)),
                    Err(error) => Err(error.to_string()),
                },
            });
            if let Ok(painter) = made {
                return (Some(painter), attempts);
            }
        }
        (None, attempts)
    }

    fn at(window: &Arc<Window>, text: &SharedText, level: GlLevel, scenes: bool) -> Result<Self, GpuError> {
        let actual = window.inner_size();
        let size = (actual.width.max(1), actual.height.max(1));
        let started = Instant::now();
        let mut context = GlWindow::new(Arc::clone(window), size, level)?;
        let made = Instant::now();
        let frame = GlFramePresenter::new(context.gl(), level)?;
        let framed = Instant::now();
        let importer = importer_of(&context);
        let scene = scenes
            .then(|| GlSceneRenderer::new(context.gl(), level, text.clone()))
            .transpose()?
            .map(|mut scene| {
                scene.set_dma_buf_importer(importer);
                scene
            });
        let timer = GlTimer::new(context.gl(), level);
        context.park()?;
        let millis = |from: Instant, to: Instant| to.duration_since(from).as_millis();
        let timed = timer.as_ref().map_or("not measured", |timer| timer.source().name());
        let resets = if context.tells_resets() { "told" } else { "not told" };
        let opening = format!(
            "context {} ms, frame programs {} ms, scene programs {} ms, GPU time: {timed}, GPU resets: {resets}",
            millis(started, made),
            millis(made, framed),
            millis(framed, Instant::now())
        );
        Ok(Self {
            context,
            frame,
            scene,
            overlay: None,
            text: text.clone(),
            timer,
            size,
            whole_frames: std::env::var("ZELAZO_PARTIAL_PRESENT").is_ok_and(|value| value == "0"),
            overlaid: false,
            last_damage: None,
            opening,
        })
    }

    /// The level drawn at, with the version, renderer and vendor of the context.
    pub fn describe(&self) -> String {
        format!(
            "{} renderer on {}, through {PLATFORM_API}",
            self.context.level().name(),
            self.context.describe()
        )
    }

    /// What draws this window's video, for decoders that want to decode on its GPU.
    pub fn render_device(&self) -> RenderDevice {
        RenderDevice {
            description: self.describe(),
            drm_render_node: self.context.render_node().map(Path::to_path_buf),
            imports_dma_buf: self.scene.as_ref().is_some_and(GlSceneRenderer::imports_dma_buf),
            native: Some(Arc::new(GlDevice {
                level: self.context.level(),
            })),
        }
    }

    pub fn read_pixels(&mut self) -> Result<Option<((u32, u32), Vec<u8>)>, GpuError> {
        self.context.make_current()?;
        self.frame.read_pixels(self.context.gl())
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }

    pub fn show(&mut self, frame: Frame) -> Result<Report, GpuError> {
        let Frame {
            size,
            content,
            damage,
            overlay,
            started,
        } = frame;
        // A resize is on its way, and that event paints at the new size.
        if size != self.size || size.0 == 0 || size.1 == 0 {
            return Ok(Report::lost(content.into_pixels(), false));
        }
        self.context.make_current()?;
        if self.context.size() != size {
            self.context.resize(size.0, size.1)?;
        }
        let gl = self.context.gl();
        let timed = overlay.is_some() || crate::options::gpu_time_always();
        let timing = self.timer.as_mut().filter(|_| timed).and_then(|timer| timer.begin(gl));
        let unchanged = damage.as_ref().is_some_and(Vec::is_empty);
        let (mut bytes, mut regions, mut stats, mut pixels) = (0, 0, None, None);
        let fresh;
        // What of the frame texture differs from the frame before; `None` when that may be all of it.
        let changed: Option<Vec<PixelRect>>;
        match content {
            Content::Scene {
                list,
                background,
                media,
            } => {
                let level = self.context.level();
                let scene = match &mut self.scene {
                    Some(scene) => scene,
                    empty => {
                        let scene = empty.insert(GlSceneRenderer::new(gl, level, self.text.clone())?);
                        scene.set_dma_buf_importer(importer_of(&self.context));
                        scene
                    }
                };
                let (canvas, new) = self.frame.canvas(gl, size)?;
                fresh = new;
                changed = damage.map(|regions| regions.iter().map(|region| region.grown(size)).collect());
                if fresh || !unchanged {
                    let prepared = scene.prepare(gl, &list, &*media, size, background);
                    if let Some(refused) = scene.take_refused() {
                        return Err(refused);
                    }
                    let scissored = changed
                        .clone()
                        .filter(|_| !fresh)
                        .map(|regions| merged_regions(regions, MAX_SCISSORED_REGIONS));
                    match scissored {
                        Some(scissored) => {
                            scene.draw_regions(gl, &canvas, &scissored);
                            regions = scissored.len();
                        }
                        None => scene.draw(gl, &canvas),
                    }
                    bytes = prepared.instance_bytes + prepared.texture_bytes;
                    stats = Some(prepared);
                }
            }
            Content::Pixels(rgba) => {
                let uploaded = self.frame.upload(gl, size, &rgba, damage.as_deref())?;
                (bytes, regions, fresh) = (uploaded.bytes, uploaded.regions, uploaded.reallocated);
                changed = damage;
                pixels = Some(rgba);
            }
        }
        if let Some(list) = &overlay {
            let renderer = match &mut self.overlay {
                Some(renderer) => renderer,
                empty => empty.insert(GlSceneRenderer::new(gl, self.context.level(), self.text.clone())?),
            };
            // Never cleared to: the overlay is drawn over the frame.
            let unused = Color::rgb(0, 0, 0);
            bytes += renderer.prepare(gl, list, &NoAssets, size, unused).instance_bytes;
        }
        let painted = Instant::now();
        // A window buffer that still holds an older frame only needs what changed since: a whole-screen copy is the
        // main cost of a frame on a weak GPU.
        let clean = !(self.whole_frames || self.overlaid || overlay.is_some() || fresh);
        let known = changed.as_deref().filter(|_| clean);
        let age = u8::try_from(self.context.buffer_age()).unwrap_or(u8::MAX);
        let stale = known.and_then(|damage| stale_regions(age, damage, self.last_damage.as_deref()));
        self.frame.draw(gl, size, stale.as_deref());
        if let (true, Some(renderer)) = (overlay.is_some(), &self.overlay) {
            renderer.draw_over(gl, &GlTarget::window(size));
        }
        if let (Some(timer), Some(timing)) = (&mut self.timer, timing) {
            timer.end(gl, timing);
        }
        let gpu_us = self
            .timer
            .as_mut()
            .and_then(|timer| timer.latest_us(gl))
            .filter(|_| timed);
        self.context.window().pre_present_notify();
        self.context.present(known.filter(|_| stale.is_some()))?;
        // Asked last, so a reset while this frame was drawn is not taken for a frame on the screen.
        self.context.check_reset()?;
        self.overlaid = overlay.is_some();
        // The next buffer but one showed the frames with an overlay: whole frames until neither did.
        self.last_damage = changed.filter(|_| clean);
        Ok(Report {
            shown: Some(Shown {
                bytes: bytes as u64,
                regions: regions as u64,
                scene: stats,
                paint_us: micros(started, painted),
                present_us: micros(painted, Instant::now()),
                gpu_us,
            }),
            lost: false,
            retry: false,
            pixels,
        })
    }
}

/// The window's DMA-BUF importer; `ZELAZO_DMABUF=whole` imports frames whole first (the driver converts them), to try
/// on a device the way taken where a driver refuses planes.
fn importer_of(context: &GlWindow<Arc<Window>>) -> Option<DmaBufImporter> {
    let whole = std::env::var("ZELAZO_DMABUF").is_ok_and(|value| value == "whole");
    context
        .dma_buf_importer()
        .map(|importer| if whole { importer.whole_first() } else { importer })
}
