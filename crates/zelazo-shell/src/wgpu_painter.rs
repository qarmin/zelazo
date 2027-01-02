//! The window drawn by wgpu: the display list on the GPU, or the CPU renderer's frame uploaded to a texture.

use std::sync::Arc;

use web_time::Instant;
use winit::{event_loop::OwnedDisplayHandle, window::Window};
use zelazo_gpu::{FramePresenter, Gpu, GpuError, GpuTimer, SceneRenderer, Timing, merged_regions, wgpu};
use zelazo_scene::NoAssets;
use zelazo_text::SharedText;
use zelazo_theme::Color;
use zelazo_video::RenderDevice;

use crate::{
    frame::{Content, Frame},
    painter::{MAX_SCISSORED_REGIONS, Report, Shown, micros},
};

/// What a window drawn by wgpu is made of, once an adapter and a surface are found.
pub(crate) struct BuiltGpu {
    pub painter: GpuPainter,
    pub on_gpu: bool,
    pub drawing: &'static str,
    pub backend: String,
    pub device: RenderDevice,
    pub size: (u32, u32),
}

impl GpuPainter {
    /// Configures the surface and makes the renderers on `gpu`.
    pub(crate) fn build(
        window: &Arc<Window>,
        gpu: Gpu,
        surface: wgpu::Surface<'static>,
        text: SharedText,
    ) -> Result<BuiltGpu, GpuError> {
        let actual = window.inner_size();
        gpu.fits((actual.width, actual.height))?;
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
        let scene = on_gpu.then(|| Box::new(SceneRenderer::new(&gpu.device, frame.source_format(), text.clone())));
        let backend = format!("{}, surface {:?}", gpu.describe(), config.format);
        let device = if on_gpu {
            gpu.render_device()
        } else {
            crate::gfx::cpu_device()
        };
        let size = (config.width, config.height);
        let timer = GpuTimer::new(&gpu.device, &gpu.queue);
        let painter = Self {
            window: Arc::clone(window),
            surface: Some(surface),
            gpu,
            config,
            frame,
            copies,
            scene,
            overlay: None,
            text,
            timer,
        };
        Ok(BuiltGpu {
            painter,
            on_gpu,
            drawing,
            backend,
            device,
            size,
        })
    }
}

pub(crate) fn instance(display: &OwnedDisplayHandle, backends: wgpu::Backends) -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display.clone())).with_env();
    descriptor.backends = backends;
    wgpu::Instance::new(descriptor)
}

pub(crate) struct GpuPainter {
    pub window: Arc<Window>,
    /// `None` while the app is off the screen on Android: the window's surface dies then, the device and the renderers do not.
    pub surface: Option<wgpu::Surface<'static>>,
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
        // wgpu refuses a surface without area; the size that follows configures it.
        if width == 0 || height == 0 {
            return;
        }
        (self.config.width, self.config.height) = (width, height);
        // A window too large for the device is the next frame's failure.
        if let (Some(surface), Ok(())) = (&self.surface, self.gpu.fits((width, height))) {
            surface.configure(&self.gpu.device, &self.config);
        }
    }

    pub fn suspend(&mut self) {
        self.surface = None;
    }

    /// Makes the surface again on the window the system gave back, keeping the device and everything drawn on it.
    pub fn resume(&mut self, window: &Arc<Window>) -> Result<(), GpuError> {
        let surface = self
            .gpu
            .instance
            .create_surface(Arc::clone(window))
            .map_err(|error| GpuError::Surface(error.to_string()))?;
        let actual = window.inner_size();
        (self.config.width, self.config.height) = (actual.width.max(1), actual.height.max(1));
        surface.configure(&self.gpu.device, &self.config);
        self.window = Arc::clone(window);
        self.surface = Some(surface);
        Ok(())
    }

    /// A frame during which the device was lost or reported an error is a failure, whatever became of it.
    pub fn show(&mut self, frame: Frame) -> Result<Report, GpuError> {
        self.gpu.fits((self.config.width, self.config.height))?;
        let report = self.paint(frame);
        match self.gpu.take_fault() {
            Some(fault) => Err(fault),
            None => report,
        }
    }

    /// The device goes as it does when a driver resets it.
    pub fn lose_device(&self) {
        self.gpu.device.destroy();
        // A device that destroys itself tells so in the next poll, one that is lost at once.
        drop(self.gpu.device.poll(wgpu::PollType::Poll));
    }

    /// Brings the frame texture up to date and presents it. The texture is updated also when the surface turns
    /// out not to be ready, so no damage is lost.
    fn paint(&mut self, frame: Frame) -> Result<Report, GpuError> {
        let Frame {
            size,
            content,
            damage,
            overlay,
            started,
        } = frame;
        let Some(surface) = &self.surface else {
            return Ok(Report::lost(content.into_pixels(), false));
        };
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
        let texture = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                submit(&mut self.timer, queue, encoder, timing);
                surface.configure(device, &self.config);
                return Ok(Report::lost(pixels, true));
            }
            // Nothing to draw on right now (hidden window, busy compositor); the next event tries again.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                submit(&mut self.timer, queue, encoder, timing);
                return Ok(Report::lost(pixels, false));
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(GpuError::Surface("it gives no frame to draw on".to_owned()));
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
