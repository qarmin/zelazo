//! `screenshot` with `source: "window"`: the frame the window's renderer drew, read back from the graphics card.

use std::sync::Arc;

use serde_json::Value;
use zelazo_app::App;
use zelazo_protocol::WindowFrame;
use zelazo_raster_cpu::Frame;
use zelazo_scene::{Assets, DisplayList};

use super::Handler;
use crate::{options::ShellError, painter::Report};

/// The request wants the window's own pixels.
pub(super) fn asked(request: &Value) -> bool {
    request.get("method").and_then(Value::as_str) == Some("screenshot")
        && request.pointer("/params/source").and_then(Value::as_str) == Some("window")
}

/// It wants the debug overlay over them.
pub(super) fn with_overlay(request: &Value) -> bool {
    request.pointer("/params/overlay").and_then(Value::as_bool) == Some(true)
}

impl<A: App> Handler<A> {
    /// What the painter drew for the state the application is in now: a frame the window still owes is shown first,
    /// so the picture and the reference frame it is compared with are of one moment, drawn from the same media.
    pub(super) fn capture(&mut self, overlay: DisplayList) -> Result<WindowFrame, String> {
        if self.gfx.is_none() {
            return Err("the window is not open yet".to_owned());
        }
        let (report, drawn) = match self.show_and_read() {
            // Once more with what draws the window after the failure.
            Err(error) => self.recover(error).and_then(|()| self.show_and_read()),
            read => read,
        }
        .map_err(|error| error.to_string())?;
        let Some(gfx) = &self.gfx else {
            return Err("the window is not open yet".to_owned());
        };
        let drawn_from = gfx.drawn_media.clone().map(|media| media as Arc<dyn Assets>);
        if let Some(report) = report {
            self.release_timers();
            self.finish(report);
        }
        Ok(WindowFrame {
            picture: drawn?,
            overlay,
            drawn_from,
        })
    }
}

impl<A: App> Handler<A> {
    fn show_and_read(&mut self) -> Result<(Option<Report>, Result<Frame, String>), ShellError> {
        let owed = self.next_frame()?;
        match &mut self.gfx {
            Some(gfx) => gfx.link.capture(owed),
            None => Ok((None, Err("the window is not open yet".to_owned()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::asked;

    #[test]
    fn only_a_screenshot_of_the_window_source_asks_for_the_windows_pixels() {
        assert!(asked(&json!({"method": "screenshot", "params": {"source": "window"}})));
        assert!(!asked(&json!({"method": "screenshot"})));
        assert!(!asked(
            &json!({"method": "screenshot", "params": {"source": "reference"}})
        ));
        assert!(!asked(&json!({"method": "window", "params": {"source": "window"}})));
        assert!(!asked(&json!({"method": "screenshot", "params": {"path": "window"}})));
    }
}
