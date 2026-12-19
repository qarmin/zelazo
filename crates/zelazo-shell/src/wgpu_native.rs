//! The window drawn by wgpu on a desktop: the first backend of the plan with an adapter, found on this thread.

use std::sync::Arc;

use winit::{event_loop::OwnedDisplayHandle, window::Window};
use zelazo_gpu::{Gpu, GpuError, window_plan};

use crate::{
    gfx::{Gfx, Soft, describe_attempt},
    options::{Renderer, ShellError},
    painter::Painter,
    render::Link,
    wgpu_painter::{GpuPainter, instance},
};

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
            |backends| instance(&display, backends),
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
        let Soft {
            text,
            threaded,
            proxy,
            attempts: _,
            drawing: _,
        } = soft;
        let built = GpuPainter::build(&window, gpu, surface, text)?;
        Ok(Self {
            window,
            link: Link::new(Painter::Gpu(Box::new(built.painter)), threaded, proxy)?,
            size: built.size,
            on_gpu: built.on_gpu,
            attempts,
            drawing: built.drawing,
            backend: built.backend,
            device: built.device,
            ready: true,
            made: None,
            drawn_media: None,
        })
    }
}
