//! `window` requests answered later. With `next_frame: true` the answer waits for the main window's next frame, shown
//! or lost, so a script that moves something and wants it on screen asks once instead of asking for the counters in a
//! loop (which kept a core busy and cost a window at 60 fps a tenth of a core in the asking alone). With `pick: true`
//! it waits until the user points at a node.

use std::time::Duration;

use serde_json::{Value, json};
use web_time::Instant;
use zelazo_app::App;
use zelazo_ir::WindowId;
use zelazo_protocol::WINDOW_METHOD;

use super::{Answer, Handler};

/// A frame that does not come within this (a covered window its compositor does not ask to draw) is not waited for.
const FRAME_WITHIN: Duration = Duration::from_millis(250);
/// How long the user has to point at a node when the request does not say (`timeout_ms`).
const PICK_WITHIN: Duration = Duration::from_mins(1);
/// More than anybody waits; it keeps a number from the wire out of the range where an `Instant` overflows.
const LONGEST: Duration = Duration::from_hours(24);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum For {
    Frame,
    Pick,
}

/// What a request waits for, and for how long.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Asked {
    id: Value,
    what: For,
    within: Duration,
}

pub(super) struct Parked {
    answer: Answer,
    id: Value,
    what: For,
    until: Instant,
}

/// A single `window` request that asks to be answered later: after the main window's next frame, when it is about
/// that window, or once a node was picked.
pub(super) fn asked(line: &str) -> Option<Asked> {
    if !line.contains("next_frame") && !line.contains("pick") {
        return None;
    }
    let request: Value = serde_json::from_str(line).ok()?;
    if request.get("method").and_then(Value::as_str) != Some(WINDOW_METHOD) {
        return None;
    }
    let is_set = |name: &str| request.pointer(name).and_then(Value::as_bool) == Some(true);
    let about_main = request
        .pointer("/params/window")
        .and_then(Value::as_u64)
        .is_none_or(|id| id == u64::from(WindowId::MAIN.0));
    let (what, within) = if is_set("/params/pick") {
        let asked = request.pointer("/params/timeout_ms").and_then(Value::as_u64);
        (For::Pick, asked.map_or(PICK_WITHIN, Duration::from_millis).min(LONGEST))
    } else if is_set("/params/next_frame") && about_main {
        (For::Frame, FRAME_WITHIN)
    } else {
        return None;
    };
    Some(Asked {
        id: request.get("id").cloned().unwrap_or(Value::Null),
        what,
        within,
    })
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

    /// Keeps `answer` for later; `false` when what it asks for is not coming (no frame is on its way), and the caller
    /// answers now.
    pub(super) fn park(&mut self, answer: &Answer, asked: Asked) -> bool {
        let coming = match asked.what {
            For::Frame => self.frame_coming(),
            For::Pick => self.session.picking(),
        };
        if coming {
            self.parked.push(Parked {
                answer: answer.clone(),
                id: asked.id,
                what: asked.what,
                until: Instant::now() + asked.within,
            });
        }
        coming
    }

    /// Answers the parked requests with the window's counters as they are now: those whose time is up, those waiting
    /// for a frame when `shown` (a frame of the main window came, or none is coming any more), and those waiting for a
    /// node once one was picked or nobody picks any more.
    pub(super) fn release_parked(&mut self, shown: bool) {
        if self.parked.is_empty() || self.place_id != WindowId::MAIN {
            return;
        }
        let now = Instant::now();
        let picking = self.session.picking();
        let (due, kept): (Vec<Parked>, Vec<Parked>) =
            std::mem::take(&mut self.parked).into_iter().partition(|parked| {
                let came = match parked.what {
                    For::Frame => shown,
                    For::Pick => !picking,
                };
                came || parked.until <= now
            });
        self.parked = kept;
        let picks = |parked: &[Parked]| parked.iter().any(|parked| parked.what == For::Pick);
        if picking && picks(&due) && !picks(&self.parked) {
            self.session.set_picking(false);
        }
        for parked in due {
            let line = json!({"jsonrpc": "2.0", "id": parked.id, "method": WINDOW_METHOD}).to_string();
            // The controller may have hung up meanwhile; then nobody reads the answer.
            drop(parked.answer.send(self.session.request(&line)));
        }
    }

    /// When the first parked request stops waiting.
    pub(super) fn parked_until(&self) -> Option<Instant> {
        self.parked.iter().map(|parked| parked.until).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_window_request_about_the_main_window_waits_for_its_frame() {
        let line = r#"{"jsonrpc":"2.0","id":7,"method":"window","params":{"wheel":{"dy":4},"next_frame":true}}"#;
        let frame = Asked {
            id: json!(7),
            what: For::Frame,
            within: FRAME_WITHIN,
        };
        assert_eq!(asked(line), Some(frame));
        assert!(asked(r#"{"id":1,"method":"window","params":{"next_frame":true,"window":0}}"#).is_some());
        assert!(asked(r#"{"id":1,"method":"window","params":{"next_frame":true,"window":1}}"#).is_none());
        assert!(asked(r#"{"id":1,"method":"window","params":{"next_frame":false}}"#).is_none());
        assert!(asked(r#"{"id":1,"method":"tree","params":{"next_frame":true}}"#).is_none());
        assert!(asked(r#"[{"id":1,"method":"window","params":{"next_frame":true}}]"#).is_none());
    }

    #[test]
    fn a_pick_waits_as_long_as_it_says() {
        let within = |line: &str| {
            asked(line)
                .filter(|asked| asked.what == For::Pick)
                .map(|asked| asked.within)
        };
        assert_eq!(
            within(r#"{"id":1,"method":"window","params":{"pick":true}}"#),
            Some(PICK_WITHIN)
        );
        let line = r#"{"id":1,"method":"window","params":{"pick":true,"timeout_ms":500,"window":1}}"#;
        assert_eq!(within(line), Some(Duration::from_millis(500)));
        let line = format!(
            r#"{{"id":1,"method":"window","params":{{"pick":true,"timeout_ms":{}}}}}"#,
            u64::MAX
        );
        assert_eq!(within(&line), Some(LONGEST));
        assert_eq!(within(r#"{"id":1,"method":"window","params":{"pick":false}}"#), None);
    }
}
