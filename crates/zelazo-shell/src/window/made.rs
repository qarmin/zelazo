//! The end of the startup report: how the window draws, once its painter is made.

use winit::event_loop::ActiveEventLoop;
use zelazo_app::App;
use zelazo_gpu::GpuError;
use zelazo_video::RenderDevice;

use super::{Handler, windowing};
use crate::{gfx::describe_attempt, render::Made};

impl<A: App> Handler<A> {
    /// Builds the first frame while the render thread makes the painter, then waits for it. The window's thread does
    /// not go back to the event loop meanwhile: Vivante's EGL hands the render thread no display while this thread
    /// reads the display's events.
    pub(super) fn first_frame_while_made(&mut self, event_loop: &ActiveEventLoop) {
        let drawn = self.redraw();
        let made = self
            .gfx
            .as_mut()
            .and_then(|gfx| gfx.made.take())
            .map(|made| made.recv());
        let made = made.map(|made| {
            made.unwrap_or_else(|_| Made {
                attempts: Vec::new(),
                backend: None,
                device: RenderDevice::default(),
            })
        });
        // A render thread that made no painter has ended, so the first frame could not reach it: the reason the
        // painter gave is the one to tell, not that the thread is gone.
        let no_painter = made.as_ref().is_some_and(|made| made.backend.is_none());
        self.report_graphics(event_loop, made);
        if let (false, Err(error)) = (no_painter, drawn) {
            self.fail(event_loop, error);
        }
    }

    /// Prints the startup report with the window's graphics: at once for a painter made on the window's thread,
    /// with `made` when the render thread made it. A render thread that could not make one fails the window.
    pub(super) fn report_graphics(&mut self, event_loop: &ActiveEventLoop, made: Option<Made>) {
        let (Some(gfx), Some(mut report)) = (self.gfx.as_mut(), self.report.take()) else {
            return;
        };
        let failed = match made {
            Some(Made {
                attempts,
                backend: Some(backend),
                device,
            }) => {
                gfx.attempts = attempts;
                gfx.backend = backend;
                gfx.device = device;
                gfx.ready = true;
                None
            }
            Some(Made {
                attempts,
                backend: None,
                ..
            }) => Some(attempts.iter().map(describe_attempt).collect::<Vec<_>>()),
            None => None,
        };
        let scale = f64::from(self.options.scale_of(gfx.window.scale_factor()));
        let asked = self.session.harness().window();
        report.extend(crate::startup::graphics(gfx, windowing(event_loop), asked, scale));
        if self.asked.is_some() {
            report.extend(crate::startup::size_warning(asked, scale, gfx.size));
        }
        crate::startup::print(&self.options, &report, failed.is_some());
        self.session.counters.backend.clone_from(&gfx.backend);
        if let (None, Some(videos)) = (&failed, self.session.harness().video_hub()) {
            videos.set_render_device(Some(gfx.device.clone()));
        }
        if let Some(tried) = failed {
            self.fail(event_loop, GpuError::NoAdapter(tried.join("; ")).into());
        }
    }
}
