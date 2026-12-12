//! The window drawn by wgpu: the display list on the GPU, or the CPU renderer's frame uploaded to a texture.

use std::sync::Arc;
use std::time::Instant;

use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;
use zelazo_gpu::{FramePresenter, Gpu, GpuError, GpuTimer, SceneRenderer, Timing, merged_regions, wgpu, window_plan};
use zelazo_scene::NoAssets;
use zelazo_text::SharedText;
use zelazo_theme::Color;

use crate::frame::{Content, Frame};
use crate::gfx::{Gfx, Soft, describe_attempt};
use crate::options::{Renderer, ShellError};
use crate::painter::{MAX_SCISSORED_REGIONS, Painter, Report, Shown, micros};
use crate::render::Link;

impl Gfx {
    /// The window drawn by wgpu: the first backend of the plan with an adapter, else glow, else the CPU renderer.
    pub(crate) fn wgpu_or_glow(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        renderer: Renderer,
        mut soft: Soft,
    ) -> Result<Self, ShellError> {
        let (found, attempts) = Gpu::for_window(
            &window_plan(),
            |backends| {
                let mut descriptor =
                    wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display.clone())).with_env();
                descriptor.backends = backends;
                wgpu::Instance::new(descriptor)
            },
            |instance| {
                instance
                    .create_surface(Arc::clone(&window))
                    .map_err(|error| error.to_string())
            },
        );
        let Some((gpu, surface)) = found else {
            if renderer == Renderer::Gpu {
                let tried: Vec<String> = attempts.iter().map(describe_attempt).collect();
                return Err(GpuError::NoAdapter(tried.join("; ")).into());
            }
            soft.attempts = attempts;
            soft.drawing = "the CPU reference renderer: no graphics adapter could be used (the tries above)";
            return Self::glow_or_soft(display, window, soft);
        };
        if renderer == Renderer::Auto && gpu.blank_window().is_some() {
            drop(surface);
            drop(gpu);
            soft.attempts = attempts;
            soft.drawing = "the CPU reference renderer: wgpu's GL surface stays blank on Vivante GPUs \
                            (ZELAZO_RENDERER=gpu uses it anyway) and glow could not be used (the tries above)";
            return Self::glow_or_soft(display, window, soft);
        }
        let actual = window.inner_size();
        let mut config = surface
            .get_default_config(&gpu.adapter, actual.width.max(1), actual.height.max(1))
            .ok_or_else(|| GpuError::Surface("the adapter cannot present to this window".to_owned()))?;
        let capabilities = surface.get_capabilities(&gpu.adapter);
        if let Some(format) = display_format(&capabilities) {
            config.format = format;
            config.color_space = wgpu::SurfaceColorSpace::Srgb;
        }
        let on_gpu = !config.format.has_srgb_suffix();
        let drawing = if config.format.has_srgb_suffix() {
            "the CPU reference renderer: the surface only offers sRGB formats, which the GPU pass cannot use"
        } else {
            "the GPU, the display list drawn by wgpu"
        };
        // A plain copy of the frame texture is cheaper than a pass that draws it, where the surface allows one.
        let copies = on_gpu && capabilities.usages.contains(wgpu::TextureUsages::COPY_DST);
        if copies {
            config.usage |= wgpu::TextureUsages::COPY_DST;
        }
        surface.configure(&gpu.device, &config);
        // The GPU pass blends encoded colors as the reference does, which an encoding surface would undo.
        let frame = if on_gpu {
            FramePresenter::for_canvas(&gpu.device, config.format)
        } else {
            FramePresenter::new(&gpu.device, config.format)
        };
        let Soft {
            text,
            threaded,
            proxy,
            attempts: _,
            drawing: _,
        } = soft;
        let scene = on_gpu.then(|| Box::new(SceneRenderer::new(&gpu.device, frame.source_format(), text.clone())));
        let backend = format!("{}, surface {:?}", gpu.describe(), config.format);
        let device = if on_gpu {
            gpu.render_device()
        } else {
            crate::gfx::cpu_device()
        };
        let size = (config.width, config.height);
        let timer = GpuTimer::new(&gpu.device, &gpu.queue);
        let painter = GpuPainter {
            window: Arc::clone(&window),
            surface,
            gpu,
            config,
            frame,
            copies,
            scene,
            overlay: None,
            text,
            timer,
        };
        Ok(Self {
            window,
            link: Link::new(Painter::Gpu(Box::new(painter)), threaded, proxy)?,
            size,
            on_gpu,
            attempts,
            drawing,
            backend,
            device,
            ready: true,
            made: None,
            drawn_media: None,
        })
    }
}

pub(crate) struct GpuPainter {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub gpu: Gpu,
    pub config: wgpu::SurfaceConfiguration,
    /// The last frame as a texture of the window's size, copied to the surface on every present. The CPU
    /// renderer's frame is uploaded into it, or `scene` draws into it; either way only where something changed.
    pub frame: FramePresenter,
    /// The surface takes the frame as a copy; otherwise a pass draws it.
    pub copies: bool,
    /// Draws the display list on the GPU; `None` when the window shows the frame of the CPU renderer.
    pub scene: Option<Box<SceneRenderer>>,
    /// Draws the debug overlay over the frame; made when the overlay is first shown.
    pub overlay: Option<Box<SceneRenderer>>,
    pub text: SharedText,
    /// `None` when the device cannot time its commands.
    pub timer: Option<GpuTimer>,
}

impl GpuPainter {
    pub fn resize(&mut self, width: u32, height: u32) {
        (self.config.width, self.config.height) = (width, height);
        self.surface.configure(&self.gpu.device, &self.config);
    }

    /// Brings the frame texture up to date and presents it. The texture is updated also when the surface turns
    /// out not to be ready, so no damage is lost.
    pub fn show(&mut self, frame: Frame) -> Result<Report, GpuError> {
        let Frame {
            size,
            content,
            damage,
            overlay,
            started,
        } = frame;
        let window = (self.config.width, self.config.height);
        let (device, queue) = (&self.gpu.device, &self.gpu.queue);
        let unchanged = damage.as_ref().is_some_and(Vec::is_empty);
        let (mut bytes, mut regions, mut stats, mut pixels) = (0, 0, None, None);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        // A resize is on its way, and that event paints at the new size.
        if size != window {
            return Ok(Report::lost(content.into_pixels(), false));
        }
        let timed = overlay.is_some() || crate::options::gpu_time_always();
        let timing = self
            .timer
            .as_mut()
            .filter(|_| timed)
            .and_then(|timer| timer.begin(&mut encoder));
        match content {
            Content::Scene {
                list,
                background,
                media,
            } => {
                let (Some(renderer), Some((canvas, fresh))) = (&mut self.scene, self.frame.canvas(device, size)) else {
                    return Ok(Report::lost(None, false));
                };
                if fresh || !unchanged {
                    let prepared = renderer.prepare(device, queue, &list, &*media, size, background);
                    let scissored = damage.as_deref().filter(|_| !fresh);
                    match scissored {
                        Some(scissored) => {
                            let grown = scissored.iter().map(|region| region.grown(size)).collect();
                            let grown = merged_regions(grown, MAX_SCISSORED_REGIONS);
                            renderer.draw_regions(&mut encoder, canvas, &grown);
                            regions = grown.len();
                        }
                        None => renderer.draw(&mut encoder, canvas),
                    }
                    bytes = prepared.instance_bytes + prepared.texture_bytes;
                    stats = Some(prepared);
                }
            }
            Content::Pixels(rgba) => {
                let uploaded = self.frame.upload(device, queue, size, &rgba, damage.as_deref())?;
                (bytes, regions) = (uploaded.bytes, uploaded.regions);
                pixels = Some(rgba);
            }
        }
        if let Some(list) = &overlay {
            let (format, text) = (self.config.format, &self.text);
            let renderer = self
                .overlay
                .get_or_insert_with(|| Box::new(SceneRenderer::new(device, format, text.clone())));
            // Never cleared to: the overlay is drawn over the frame.
            let unused = Color::rgb(0, 0, 0);
            bytes += renderer
                .prepare(device, queue, list, &NoAssets, window, unused)
                .instance_bytes;
        }
        let painted = Instant::now();
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                submit(&mut self.timer, queue, encoder, timing);
                self.surface.configure(device, &self.config);
                return Ok(Report::lost(pixels, true));
            }
            // Nothing to draw on right now (hidden window, busy compositor); the next event tries again.
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                submit(&mut self.timer, queue, encoder, timing);
                return Ok(Report::lost(pixels, false));
            }
        };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        if !(self.copies && self.frame.copy_to(&mut encoder, &texture.texture)) {
            self.frame.draw(&mut encoder, &view);
        }
        if let (true, Some(renderer)) = (overlay.is_some(), &self.overlay) {
            renderer.draw_over(&mut encoder, &view);
        }
        submit(&mut self.timer, queue, encoder, timing);
        self.window.pre_present_notify();
        queue.present(texture);
        Ok(Report {
            shown: Some(Shown {
                bytes: bytes as u64,
                regions: regions as u64,
                scene: stats,
                paint_us: micros(started, painted),
                present_us: micros(painted, Instant::now()),
                gpu_us: self
                    .timer
                    .as_mut()
                    .and_then(|timer| timer.latest_us(device))
                    .filter(|_| timed),
            }),
            lost: false,
            retry: false,
            pixels,
        })
    }
}

fn submit(
    timer: &mut Option<GpuTimer>,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    timing: Option<Timing>,
) {
    let timed = timer
        .as_ref()
        .zip(timing)
        .map(|(timer, timing)| timer.end(&mut encoder, timing));
    queue.submit([encoder.finish()]);
    if let (Some(timer), Some(timed)) = (timer, timed) {
        timer.submitted(timed);
    }
}

/// Colors are already encoded for the display, so a format that does not encode again, presented as sRGB, is the
/// direct path; 8 bits a channel first (Mesa on GNOME Wayland offers `Rgba16Float` before them, twice the bytes).
/// The color space is asked for: wgpu's default for `Rgba16Float` is linear scRGB where the compositor offers it,
/// which would show encoded colors far too light.
fn display_format(capabilities: &wgpu::SurfaceCapabilities) -> Option<wgpu::TextureFormat> {
    let direct: Vec<wgpu::TextureFormat> = capabilities
        .format_capabilities
        .iter()
        .filter(|offered| {
            !offered.format.has_srgb_suffix() && offered.color_spaces.contains(wgpu::SurfaceColorSpaces::SRGB)
        })
        .map(|offered| offered.format)
        .collect();
    let eight_bits = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm];
    direct
        .iter()
        .copied()
        .find(|format| eight_bits.contains(format))
        .or_else(|| direct.first().copied())
}
