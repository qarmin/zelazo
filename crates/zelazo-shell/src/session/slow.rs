//! What the frames of the window cost, told to the harness that keeps the slowest. None of this goes through
//! `harness_mut`: that would take in the input summed for the next frame.

use std::path::Path;

use web_time::Instant;
use zelazo_app::App;
use zelazo_ir::WindowId;
use zelazo_test::{FrameCauses, FrameEnd, Painted, SessionEvent, SessionFrame, SessionWindow, SlowFrame};

use super::Session;
use crate::session_file::SessionFile;

impl<A: App> Session<A> {
    /// Counts what the harness did for the frame; returns how many microseconds it held the window.
    pub(crate) fn count_frame(&mut self, painted: Option<Painted>, end: FrameEnd, causes: FrameCauses) -> u64 {
        let written = self.file.is_some().then(|| causes.clone());
        let held_us = self.server.harness_mut().count_frame(painted, end, causes);
        if let Some(causes) = written {
            self.write_frame(painted, SessionFrame { end, held_us, causes });
        }
        held_us
    }

    /// Writes every message and frame from now on to this file (`WindowOptions::session_file`).
    pub(crate) fn begin_file(&mut self, path: &Path, title: &str) {
        self.end_file();
        match SessionFile::begin(path, title) {
            Ok(file) => {
                self.server.harness_mut().record_updates(true);
                self.file = Some(file);
            }
            Err(error) => log::warn!(target: "zelazo", "no session in {}: {error}", path.display()),
        }
    }

    /// Ends the file with its summary beside it.
    pub(crate) fn end_file(&mut self) {
        self.write_updates();
        if self.file.take().is_some() {
            self.server.harness_mut().record_updates(false);
        }
    }

    /// The messages since the last call; the window calls it before it sleeps.
    pub(crate) fn write_updates(&mut self) {
        let Some(file) = &mut self.file else { return };
        for record in self.server.harness_mut().take_update_records() {
            file.put(record.began, WindowId::MAIN, SessionEvent::Update(record.into()));
        }
        file.send();
    }

    fn write_frame(&mut self, painted: Option<Painted>, frame: SessionFrame) {
        self.write_updates();
        let harness = self.server.harness();
        let (id, budget_us) = (harness.runtime().active_window(), harness.slow_frames().budget_us);
        let slow = (frame.held_us > budget_us)
            .then(|| harness.explain_frame(painted, frame.end))
            .flatten();
        let (width, height) = harness.window();
        let Some(file) = &mut self.file else { return };
        file.window(
            id,
            SessionWindow {
                renderer: self.counters.renderer,
                backend: self.counters.backend.clone(),
                width,
                height,
                budget_us,
            },
        );
        let what = slow.map_or(SessionEvent::Frame(frame), |slow| SessionEvent::Slow(Box::new(slow)));
        file.put(Instant::now(), id, what);
    }

    /// See `HarnessCore::count_updates_without_frame`.
    pub(crate) fn count_updates_without_frame(&mut self, least_us: u64) -> Option<SlowFrame> {
        self.server.harness_mut().count_updates_without_frame(least_us)
    }

    pub(crate) fn set_frame_budget_us(&mut self, budget_us: u64) {
        self.server.harness_mut().set_frame_budget_us(budget_us);
    }
}
