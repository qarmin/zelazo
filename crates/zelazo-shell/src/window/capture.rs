//! `screenshot` with `source: "window"`: the frame the window's renderer drew, read back from the graphics card.

use std::sync::Arc;

use serde_json::Value;
use zelazo_app::App;
use zelazo_protocol::WindowFrame;
use zelazo_scene::{Assets, DisplayList};

use super::Handler;

/// The request, or one of a batch, wants the window's own pixels.
pub(super) fn asked(line: &str) -> bool {
    fn wants(request: &Value) -> bool {
        request.get("method").and_then(Value::as_str) == Some("screenshot")
            && request.pointer("/params/source").and_then(Value::as_str) == Some("window")
    }
    // Every request has the word; only those are parsed twice.
    line.contains("\"window\"")
        && serde_json::from_str::<Value>(line).is_ok_and(|request| match &request {
            Value::Array(batch) => batch.iter().any(wants),
            single => wants(single),
        })
}

impl<A: App> Handler<A> {
    /// What the painter drew for the state the application is in now: a frame the window still owes is shown first,
    /// so the picture and the reference frame it is compared with are of one moment, drawn from the same media.
    pub(super) fn capture(&mut self, overlay: DisplayList) -> Result<WindowFrame, String> {
        if self.gfx.is_none() {
            return Err("the window is not open yet".to_owned());
        }
        let owed = self.next_frame().map_err(|error| error.to_string())?;
        let Some(gfx) = &mut self.gfx else {
            return Err("the window is not open yet".to_owned());
        };
        let (report, drawn) = gfx.link.capture(owed).map_err(|error| error.to_string())?;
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

#[cfg(test)]
mod tests {
    use super::asked;

    #[test]
    fn only_a_screenshot_of_the_window_source_asks_for_the_windows_pixels() {
        assert!(asked(
            r#"{"jsonrpc":"2.0","id":1,"method":"screenshot","params":{"source":"window"}}"#
        ));
        assert!(asked(
            r#"[{"id":1,"method":"tree"},{"id":2,"method":"screenshot","params":{"source":"window","path":"/tmp/a.png"}}]"#
        ));
        assert!(!asked(r#"{"id":1,"method":"screenshot"}"#));
        assert!(!asked(
            r#"{"id":1,"method":"screenshot","params":{"source":"reference"}}"#
        ));
        assert!(!asked(r#"{"id":1,"method":"window","params":{"source":"window"}}"#));
        assert!(!asked(r#"{"id":1,"method":"screenshot","params":{"path":"window"}}"#));
        assert!(!asked("not json \"window\""));
    }
}
