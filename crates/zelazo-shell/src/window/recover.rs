//! A window whose renderer failed goes on with another one (`fallback.rs`).

use zelazo_app::App;
use zelazo_ir::{Code, Diagnostic, WindowId};
use zelazo_test::RenderPath;

use super::Handler;
use crate::options::ShellError;

impl<A: App> Handler<A> {
    /// Lets another painter draw the window when `error` is of the one it has; gives the error back when it is not, or
    /// when nothing else can draw.
    pub(super) fn recover(&mut self, error: ShellError) -> Result<(), ShellError> {
        if !matches!(error, ShellError::Gpu(_) | ShellError::RenderThread(_)) {
            return Err(error);
        }
        // A window still waiting for its first painter tells why it got none.
        let Some(mut gfx) = self.gfx.take_if(|gfx| gfx.ready) else {
            return Err(error);
        };
        let was = std::mem::take(&mut gfx.backend);
        let replaced = gfx.replace_painter(&self.session.harness().text_engine());
        if let Err(tried) = replaced {
            log::error!("what drew the window failed and nothing else can draw it: {tried}");
            self.gfx = Some(gfx);
            return Err(error);
        }
        self.take_on(&gfx);
        self.session.counters.renderer = if gfx.on_gpu { RenderPath::Gpu } else { RenderPath::Cpu };
        self.session.counters.backend.clone_from(&gfx.backend);
        self.session.counters.replaced_renderers += 1;
        if self.place_id == WindowId::MAIN
            && let Some(videos) = self.session.harness().video_hub()
        {
            videos.set_render_device(Some(gfx.device.clone()));
        }
        let message = format!("{was} failed ({error}), now {} draws the window", gfx.backend);
        self.session
            .harness_mut()
            .runtime_mut()
            .report(Diagnostic::new(Code::RendererReplaced, message).hint(
            "the driver failed or was reset; ZELAZO_RENDERER picks another renderer from the start (docs/DEBUGGING.md)",
        ));
        self.spare = None;
        self.stale = true;
        self.release_timers();
        gfx.window.request_redraw();
        self.gfx = Some(gfx);
        Ok(())
    }
}
