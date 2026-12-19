//! The window of a page takes the painter its task made (`web_gpu.rs`).

use winit::event_loop::ActiveEventLoop;
use zelazo_app::App;

use super::Handler;

impl<A: App> Handler<A> {
    /// The page's task has made the painter (or failed to): the window draws with it from the next frame.
    pub(super) fn painter_made(&mut self, event_loop: &ActiveEventLoop) {
        let Some(made) = self.gfx.as_mut().and_then(crate::gfx::Gfx::take_made) else {
            return;
        };
        if let Err(error) = made {
            self.fail(event_loop, error.into());
            return;
        }
        let Some(gfx) = self.gfx.as_ref() else {
            return;
        };
        log::info!(target: "zelazo", "drawing: {}; {}", gfx.drawing, gfx.backend);
        self.session.counters.renderer = if gfx.on_gpu {
            zelazo_test::RenderPath::Gpu
        } else {
            zelazo_test::RenderPath::Cpu
        };
        self.session.counters.backend.clone_from(&gfx.backend);
        if let Some(videos) = self.session.harness().video_hub() {
            videos.set_render_device(Some(gfx.device.clone()));
        }
        self.stale = true;
        self.request_frame_if_needed();
    }
}
