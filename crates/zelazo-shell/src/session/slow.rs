//! What the frames of the window cost, told to the harness that keeps the slowest. None of this goes through
//! `harness_mut`: that would take in the input summed for the next frame.

use zelazo_app::App;
use zelazo_test::{FrameCauses, FrameEnd, Painted, SlowFrame};

use super::Session;

impl<A: App> Session<A> {
    /// Counts what the harness did for the frame; returns how many microseconds it held the window.
    pub(crate) fn count_frame(&mut self, painted: Option<Painted>, end: FrameEnd, causes: FrameCauses) -> u64 {
        self.server.harness_mut().count_frame(painted, end, causes)
    }

    /// See `HarnessCore::count_updates_without_frame`.
    pub(crate) fn count_updates_without_frame(&mut self, least_us: u64) -> Option<SlowFrame> {
        self.server.harness_mut().count_updates_without_frame(least_us)
    }

    pub(crate) fn set_frame_budget_us(&mut self, budget_us: u64) {
        self.server.harness_mut().set_frame_budget_us(budget_us);
    }
}
