//! Control requests: each is answered in the window it is about, once no frame of that window is with its render thread.

use serde_json::Value;
use web_time::Instant;
use zelazo_app::App;
use zelazo_ir::WindowId;
use zelazo_protocol::{answer_requests, parse_line, requests};

use super::{Answer, Handler, capture, parked};

/// A line of the control protocol not answered yet.
pub(super) struct Waiting {
    message: Value,
    answer: Answer,
}

/// The window a request names (`params.window`), the main one without it.
fn window_asked(request: &Value) -> WindowId {
    let id = request.pointer("/params/window").and_then(Value::as_u64);
    id.and_then(|id| u32::try_from(id).ok())
        .map_or(WindowId::MAIN, WindowId)
}

impl<A: App> Handler<A> {
    pub(super) fn take_request(&mut self, line: &str, answer: Answer) {
        match parse_line(line) {
            Ok(message) => self.waiting.push_back(Waiting { message, answer }),
            Err(refused) => drop(answer.send(Some(refused.to_string()))),
        }
    }

    /// Answers the requests that came, in their order. One about a window whose frame is being painted waits for its
    /// report, and those behind it too: the counters never miss a frame that is about to appear, and the pixels read
    /// back are those of the last frame.
    pub(super) fn answer_waiting(&mut self) {
        while let Some(next) = self.waiting.front() {
            let mut windows = requests(&next.message).iter().map(window_asked);
            if windows.any(|id| self.is_painting(id)) {
                return;
            }
            if let Some(Waiting { message, answer }) = self.waiting.pop_front() {
                self.answer(&message, &answer);
            }
        }
    }

    fn answer(&mut self, message: &Value, answer: &Answer) {
        let reply = answer_requests(message, |request| {
            let in_window = self.in_window(window_asked(request), |handler| handler.reply(request));
            // Not open here: the server answers with the windows that are.
            in_window.unwrap_or_else(|| self.reply(request))
        });
        // After `stale`, so a request that only changes the overlay waits for the frame that shows it.
        let parked = parked::asked(message).is_some_and(|asked| self.park(answer, asked));
        if !parked {
            // The controller may have hung up while its request waited; then nobody reads the answer.
            drop(answer.send(reply.map(|reply| reply.to_string())));
        }
    }

    /// What the window the handler works on says to one request: its counters, painter, pointer and pixels are its own.
    fn reply(&mut self, request: &Value) -> Option<Value> {
        let overlay = self.session.debug_overlay();
        // A request may move the application's clock (`hold`, `wait`, `clock`, a flick): the timers it passes come due
        // even while a window owes a frame, and the window's clock goes on from there instead of back.
        let held = self.session.release_timer_holds();
        let of_window = capture::asked(request);
        if of_window {
            if capture::with_overlay(request) {
                self.find_faults(Instant::now());
            }
            let overlay = self.session.overlay_list(Some(&[])).unwrap_or_default();
            let drawn = self.capture(overlay);
            self.session.set_window_frame(Some(drawn));
        }
        let reply = self.session.answer(request);
        if of_window {
            self.session.set_window_frame(None);
        }
        self.resize_as_asked();
        self.minimize_as_asked();
        self.fullscreen_as_asked();
        self.session.hold_timers_again(&held);
        self.clock.set_frozen(self.session.clock_frozen());
        self.clock.catch_up(self.session.harness().clock().now_ms());
        self.stale |= overlay != self.session.debug_overlay();
        reply
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_request_is_about_the_window_it_names() {
        assert_eq!(window_asked(&json!({"method": "tree"})), WindowId::MAIN);
        assert_eq!(window_asked(&json!({"params": {"window": 2}})), WindowId(2));
        assert_eq!(window_asked(&json!({"params": {"window": "x"}})), WindowId::MAIN);
    }
}
