//! The window drawn by wgpu on a desktop: the first backend of the plan with an adapter, found on this thread.

use std::sync::Arc;

use winit::{event_loop::OwnedDisplayHandle, window::Window};
use zelazo_gpu::{Attempt, Gpu, software_plan, window_plan};

use crate::{
    fallback::Drawer,
    gfx::{Drawn, Gfx, Soft},
    painter::Painter,
    wgpu_painter::{GpuPainter, instance},
};

impl Gfx {
    /// The window drawn by the first backend of the plan with an adapter, or by a `software` one only.
    pub(crate) fn by_wgpu(
        display: &OwnedDisplayHandle,
        window: &Arc<Window>,
        mut soft: Soft,
        software: bool,
    ) -> Result<Self, Vec<Attempt>> {
        let plan = if software { software_plan() } else { window_plan() };
        let (found, tried) = Gpu::for_window(
            &plan,
            |backends| instance(display, backends),
            |instance| {
                instance
                    .create_surface(Arc::clone(window))
                    .map_err(|error| error.to_string())
            },
        );
        soft.attempts.extend(tried);
        let Some((gpu, surface)) = found else {
            return Err(soft.attempts);
        };
        let blank = gpu.blank_window().is_some();
        let built = match GpuPainter::build(window, gpu, surface, soft.text.clone()) {
            Ok(built) => built,
            Err(error) => return Err(soft.failed("the surface of the window", error.to_string())),
        };
        let drawn = Drawn {
            drawer: if software { Drawer::WgpuSoftware } else { Drawer::Wgpu },
            on_gpu: built.on_gpu,
            attempts: Vec::new(),
            drawing: built.drawing,
            backend: built.backend,
            device: built.device,
        };
        let mut gfx = Self::painted_by(display, window, Painter::Gpu(Box::new(built.painter)), soft, drawn)?;
        gfx.size = built.size;
        gfx.blank = blank;
        Ok(gfx)
    }
}
