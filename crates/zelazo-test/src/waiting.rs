//! Waiting for what other threads do, and checking that an input changed nothing the user can see.

use std::time::Duration;

use web_time::Instant;
use zelazo_app::App;
use zelazo_raster_cpu::compare;

use crate::harness::Harness;

/// How far the application's clock moves, and how long the test sleeps, between two looks at the state.
const STEP_MS: u64 = 10;

impl<A: App> Harness<A> {
    /// Looks at the application until `done` says yes or `timeout` of real time passes, and tells whether it did. Each
    /// look moves the application's clock by 10 ms (timers come due) and delivers what finished tasks and other
    /// threads (a file watcher, a worker through an `Inbox`) sent, so a test needs no loop of its own.
    pub fn wait_until(&mut self, timeout: Duration, mut done: impl FnMut(&A) -> bool) -> bool {
        let start = Instant::now();
        loop {
            self.advance(STEP_MS);
            if done(self.app()) {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(STEP_MS));
        }
    }

    /// Panics when `act` changes a pixel of the window: the frame before it and after it must be the same. What a
    /// hover, a scroll that is not to move anything or a press on an inert node must leave alone.
    pub fn assert_no_visual_change(&mut self, act: impl FnOnce(&mut Self)) {
        let before = self.frame().expect("a frame before the input").clone();
        act(self);
        let after = self.frame().expect("a frame after the input");
        match compare(&before, after, 0) {
            Ok(found) if found.is_identical() => {}
            Ok(found) => panic!(
                "the input changed {} of {} pixels (largest step {}), inside {:?} (x, y, width, height)",
                found.differing, found.total, found.max_delta, found.bounds
            ),
            Err(error) => panic!("the frames cannot be compared: {error}"),
        }
    }
}
