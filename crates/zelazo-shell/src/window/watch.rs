//! The time of the window's frames and updates, told to the log or the application (`slow_watch`).

use web_time::Instant;
use zelazo_app::App;
use zelazo_test::{FrameCauses, FrameEnd, Painted, SlowFrame};

use super::Handler;
use crate::startup::warn;

impl<A: App> Handler<A> {
    /// The frame the session made ended so.
    pub(super) fn watch_frame(&mut self, painted: Option<Painted>, end: FrameEnd, causes: &FrameCauses) {
        let held_us = self.session.count_frame(painted, end, causes.clone());
        let first = self.session.counters.presented_frames == 0;
        if self.slow_watch.wants(held_us, first)
            && let Some(slow) = self.session.harness().explain_frame(painted, end)
        {
            self.tell_slow(&slow);
        }
        if end == FrameEnd::Unchanged
            && let Some(line) = self.slow_watch.unchanged(causes, Instant::now())
        {
            say(&line);
        }
    }

    /// Before the loop sleeps: messages no window owes a frame for were taken for nothing anybody sees, but the window
    /// stood still all the same.
    pub(super) fn watch_updates(&mut self) {
        self.session.write_updates();
        if self.session.timers_held() {
            return;
        }
        let threshold = self.slow_watch.threshold_us();
        if let Some(slow) = self.session.count_updates_without_frame(threshold) {
            self.tell_slow(&slow);
        }
    }

    /// Brings the outlines of the debug overlay up to the screen when it is time; returns when it will be.
    pub(super) fn look_for_faults(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let due = self.session.faults_due(now)?;
        if due > now {
            return Some(due);
        }
        // The next frame is looked at instead.
        if self.session.needs_frame() || !self.may_draw() {
            return None;
        }
        self.stale |= self.find_faults(now);
        None
    }

    /// Whether the overlay has something else to show.
    pub(super) fn find_faults(&mut self, now: Instant) -> bool {
        self.session.look_for_faults(now).unwrap_or_else(|error| {
            log::debug!(target: "zelazo", "the screen was not looked at for faults: {error}");
            false
        })
    }

    fn tell_slow(&mut self, slow: &SlowFrame) {
        if let Some(line) = self.slow_watch.tell(slow, Instant::now()) {
            say(&line);
        }
    }
}

pub(super) fn say(line: &str) {
    if std::env::var_os("ZELAZO_QUIET").is_none() {
        warn(line);
    }
}
