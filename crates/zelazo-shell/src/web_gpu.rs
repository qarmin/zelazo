//! The window of a browser page drawn by wgpu (WebGPU, else WebGL 2). A page cannot block on the promises that give
//! the adapter and the device, so the painter is made by a task of the page while the window shows nothing, and the
//! window takes it when `ShellEvent::PainterMade` says it is there.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use winit::{event_loop::OwnedDisplayHandle, window::Window};
use zelazo_gpu::{Attempt, Gpu, GpuError, window_plan};
use zelazo_video::RenderDevice;

use crate::{
    fallback::Drawer,
    gfx::{Drawn, Gfx, Soft, describe_attempt},
    painter::Painter,
    render::{Guarded, Link},
    wgpu_painter::{BuiltGpu, GpuPainter, instance},
    window::ShellEvent,
};

/// What the task made, and the backends it tried to make it.
pub(crate) type Slot = Rc<RefCell<Option<(Result<BuiltGpu, GpuError>, Vec<Attempt>)>>>;

impl Gfx {
    /// A window whose painter is on its way. It is taken to be a GPU one, so frames are built as display lists
    /// meanwhile; `Handler::painter_made` corrects that when the surface turns out to need the CPU frame.
    pub(crate) fn by_wgpu(
        display: &OwnedDisplayHandle,
        window: &Arc<Window>,
        soft: Soft,
        _software: bool,
    ) -> Result<Self, Vec<Attempt>> {
        let Soft { text, proxy, .. } = soft;
        let slot = Slot::default();
        let task = {
            let (slot, window, proxy) = (Rc::clone(&slot), Arc::clone(window), proxy.clone());
            let display = display.clone();
            async move {
                let (found, attempts) = Gpu::for_window_async(
                    &window_plan(),
                    |backends| instance(&display, backends),
                    |instance| {
                        instance
                            .create_surface(Arc::clone(&window))
                            .map_err(|error| error.to_string())
                    },
                )
                .await;
                let built = match found {
                    Some((gpu, surface)) => GpuPainter::build(&window, gpu, surface, text),
                    None => {
                        let tried: Vec<String> = attempts.iter().map(describe_attempt).collect();
                        Err(GpuError::NoAdapter(tried.join("; ")))
                    }
                };
                slot.replace(Some((built, attempts)));
                drop(proxy.proxy.send_event(ShellEvent::PainterMade(proxy.window)));
            }
        };
        wasm_bindgen_futures::spawn_local(task);
        let drawn = Drawn {
            drawer: Drawer::Wgpu,
            on_gpu: true,
            attempts: Vec::new(),
            drawing: "the GPU, the display list drawn by wgpu: the browser is still making the device",
            backend: "waiting for the browser's graphics device".to_owned(),
            device: RenderDevice::default(),
        };
        let link = Link::Inline(Box::new(Guarded::new(Painter::Pending, proxy.painter)));
        let mut gfx = Self::of(display.clone(), Arc::clone(window), link, proxy, drawn);
        gfx.web_made = Some(slot);
        Ok(gfx)
    }

    /// Puts the painter the task made in place of the pending one. A failure is the window's.
    pub(crate) fn take_made(&mut self) -> Option<Result<(), GpuError>> {
        let (built, attempts) = self.web_made.as_ref()?.take()?;
        self.web_made = None;
        Some(built.map(
            |BuiltGpu {
                 painter,
                 mut size,
                 on_gpu,
                 drawing,
                 backend,
                 device,
             }| {
                let mut painter = painter;
                if size != self.size {
                    painter.resize(self.size.0, self.size.1);
                    size = self.size;
                }
                self.link = Link::Inline(Box::new(Guarded::new(
                    Painter::Gpu(Box::new(painter)),
                    self.reporter.painter,
                )));
                self.size = size;
                self.on_gpu = on_gpu;
                self.attempts = attempts;
                self.drawing = drawing;
                self.backend = backend;
                self.device = device;
            },
        ))
    }
}
