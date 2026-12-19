//! `window` with `next_frame: true`: the answer waits for the main window's next frame, shown or lost, so a script
//! that moves something and wants it on screen asks once instead of asking for the counters in a loop (which kept a
//! core busy and cost a window at 60 fps a tenth of a core in the asking alone).

use std::time::Duration;

use serde_json::{Value, json};
use web_time::Instant;
use zelazo_app::App;
use zelazo_ir::WindowId;
use zelazo_protocol::WINDOW_METHOD;

use super::{Answer, Handler};

/// A frame that does not come within this (a covered window its compositor does not ask to draw) is not waited for.
const WITHIN: Duration = Duration::from_millis(250);

pub(super) struct Parked {
    answer: Answer,
    id: Value,
    until: Instant,
}

/// The id of a single `window` request about the main window that asks to be answered after the next frame.
pub(super) fn asked(line: &str) -> Option<Value> {
    if !line.contains("next_frame") {
        return None;
    }
    let request: Value = serde_json::from_str(line).ok()?;
    let wanted = request.get("method").and_then(Value::as_str) == Some(WINDOW_METHOD)
        && request.pointer("/params/next_frame").and_then(Value::as_bool) == Some(true)
        && request
            .pointer("/params/window")
            .and_then(Value::as_u64)
            .is_none_or(|id| id == u64::from(WindowId::MAIN.0));
    wanted.then(|| request.get("id").cloned().unwrap_or(Value::Null))
}

impl<A: App> Handler<A> {
    /// Whether a frame of the main window is on its way: owed, held back by the frame rate ceiling or painting.
    pub(super) fn frame_coming(&self) -> bool {
        self.place_id == WindowId::MAIN
            && self.gfx.is_some()
            && (self.session.needs_frame()
                || self.stale
                || self.redraw_pending
                || self.pacing.due().is_some()
                || self.gfx.as_ref().is_some_and(|gfx| gfx.link.busy()))
    }

    /// Answers `answer` after the main window's next frame when one is on its way; `false` when none is, and the
    /// caller answers now.
    pub(super) fn park(&mut self, answer: &Answer, id: Value) -> bool {
        let coming = self.frame_coming();
        if coming {
            self.parked.push(Parked {
                answer: answer.clone(),
                id,
                until: Instant::now() + WITHIN,
            });
        }
        coming
    }

    /// Answers the parked requests, all of them (after a frame of the main window, or when none is coming any more)
    /// or those whose time is up, with the window's counters as they are now.
    pub(super) fn release_parked(&mut self, all: bool) {
        if self.parked.is_empty() || self.place_id != WindowId::MAIN {
            return;
        }
        let now = Instant::now();
        let (due, kept): (Vec<Parked>, Vec<Parked>) = std::mem::take(&mut self.parked)
            .into_iter()
            .partition(|parked| all || parked.until <= now);
        self.parked = kept;
        for parked in due {
            let line = json!({"jsonrpc": "2.0", "id": parked.id, "method": WINDOW_METHOD}).to_string();
            // The controller may have hung up meanwhile; then nobody reads the answer.
            drop(parked.answer.send(self.session.request(&line)));
        }
    }

    /// When the first parked request stops waiting for its frame.
    pub(super) fn parked_until(&self) -> Option<Instant> {
        self.parked.iter().map(|parked| parked.until).min()
    }
}

#[cfg(test)]
mod tests {
    use super::asked;

    #[test]
    fn only_a_single_window_request_about_the_main_window_waits_for_its_frame() {
        let id = asked(r#"{"jsonrpc":"2.0","id":7,"method":"window","params":{"wheel":{"dy":4},"next_frame":true}}"#);
        assert_eq!(id, Some(serde_json::json!(7)));
        assert!(asked(r#"{"id":1,"method":"window","params":{"next_frame":true,"window":0}}"#).is_some());
        assert!(asked(r#"{"id":1,"method":"window","params":{"next_frame":true,"window":1}}"#).is_none());
        assert!(asked(r#"{"id":1,"method":"window","params":{"next_frame":false}}"#).is_none());
        assert!(asked(r#"{"id":1,"method":"tree","params":{"next_frame":true}}"#).is_none());
        assert!(asked(r#"[{"id":1,"method":"window","params":{"next_frame":true}}]"#).is_none());
    }
}
