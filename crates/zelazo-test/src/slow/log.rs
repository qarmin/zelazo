//! The slowest frames since somebody last asked.

use serde::{Deserialize, Serialize};
use zelazo_app::{UpdateCosts, UpdateRecord, ViewBuild};

use super::{FrameEnd, Painted, SlowFrame, Stage, held_us};
use crate::{DamageKind, FrameCauses, HarnessCore, Kept, Raster, Stages};

/// What a frame may take on a display of 60 Hz.
pub const FRAME_BUDGET_US: u64 = 16_667;
/// Slow frames kept: enough to see whether they have one reason or several.
const KEPT: usize = 8;
const NAMED_BUILDS: usize = 8;

/// What the frames since the last question cost (`HarnessCore::slow_frames`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlowFrames {
    /// What a frame may take: one refresh of the display.
    pub budget_us: u64,
    pub frames: u64,
    /// Of them the ones that took longer than the budget.
    pub over_budget: u64,
    /// Of them the ones that came out as the frame before: work for nothing.
    pub unchanged: u64,
    /// The slowest of those over the budget, slowest first.
    pub slowest: Vec<SlowFrame>,
}

impl Default for SlowFrames {
    fn default() -> Self {
        Self::of_budget(FRAME_BUDGET_US)
    }
}

impl SlowFrames {
    fn of_budget(budget_us: u64) -> Self {
        Self {
            budget_us,
            frames: 0,
            over_budget: 0,
            unchanged: 0,
            slowest: Vec::new(),
        }
    }

    /// Whether a frame that held the window for so long belongs among the slowest.
    fn wants(&self, held_us: u64) -> bool {
        let least = self.slowest.get(KEPT - 1).map_or(self.budget_us, SlowFrame::held_us);
        held_us > least.max(self.budget_us)
    }

    fn keep(&mut self, frame: SlowFrame) {
        let place = self.slowest.partition_point(|kept| kept.held_us() >= frame.held_us());
        self.slowest.insert(place, frame);
        self.slowest.truncate(KEPT);
    }
}

/// `SlowFrames` and who fills it.
#[derive(Debug, Default)]
pub(crate) struct SlowLog {
    pub(crate) found: SlowFrames,
    /// A window tells of each frame when it has painted it.
    pub(crate) by_window: bool,
    /// Since the frame counted last: a window may have the harness make several before it shows one, or show one again.
    spent: Spent,
    pub(super) counted: Spent,
    pub(super) causes: FrameCauses,
}

/// What the window's thread did for a frame.
#[derive(Debug, Default)]
pub(super) struct Spent {
    pub(super) stages: Stages,
    pub(super) updates: UpdateCosts,
    pub(super) views: Vec<ViewBuild>,
}

impl SlowLog {
    /// For frames nobody sees, which are not counted.
    pub(crate) fn apart() -> Self {
        Self {
            by_window: true,
            ..Self::default()
        }
    }

    pub(crate) fn spend(&mut self, stages: Stages, updates: UpdateCosts, views: &[ViewBuild]) {
        self.spent.stages.add(stages);
        self.spent.updates.then(updates);
        let known = &mut self.spent.views;
        for build in views {
            let same = |known: &&mut ViewBuild| known.cause == build.cause && known.key == build.key;
            if let Some(known) = known.iter_mut().find(same) {
                known.count += build.count;
            } else if known.len() < NAMED_BUILDS {
                known.push(build.clone());
            }
        }
    }
}

impl HarnessCore {
    /// The frames since the last call that took longer than a refresh of the display, slowest first, each with the
    /// stage to blame, what it did and a hint; starts anew. A harness that checks its frames leaves out what the
    /// checks and the reference painting cost.
    pub fn take_slow_frames(&mut self) -> SlowFrames {
        let anew = SlowFrames::of_budget(self.slow.found.budget_us);
        std::mem::replace(&mut self.slow.found, anew)
    }

    pub fn slow_frames(&self) -> &SlowFrames {
        &self.slow.found
    }

    /// What a frame may take before it counts as slow: one refresh of the window's display.
    pub fn set_frame_budget_us(&mut self, budget_us: u64) {
        self.slow.found.budget_us = budget_us;
    }

    /// From now on `count_frame` is called by the window, which knows what painting cost.
    pub fn count_frames_by_window(&mut self) {
        self.slow.by_window = true;
    }

    pub(crate) fn count_headless_frame(&mut self) {
        if self.slow.by_window {
            return;
        }
        let changed = |rendered: &crate::render::Rendered| rendered.stats.damage != DamageKind::None;
        let shown = self.rendered.as_ref().is_some_and(changed);
        let causes = self.frame_causes().clone();
        self.count_frame(None, if shown { FrameEnd::Shown } else { FrameEnd::Unchanged }, causes);
    }

    /// Counts what was done since the last call as one frame, drawn for `causes`, and keeps it when it is among the
    /// slowest; returns how long it held the window.
    pub fn count_frame(&mut self, painted: Option<Painted>, end: FrameEnd, causes: FrameCauses) -> u64 {
        self.slow.counted = std::mem::take(&mut self.slow.spent);
        self.slow.causes = causes;
        // Painted whole and once more in parts, which no window does.
        if self.raster == Raster::Checked {
            self.slow.counted.stages.raster_us = 0;
        }
        let held = held_us(self.slow.counted.stages, painted);
        self.count(held, end);
        if self.slow.found.wants(held)
            && let Some(frame) = self.explain_frame(painted, end)
        {
            self.slow.found.keep(frame);
        }
        held
    }

    /// The messages taken since the last frame when none is coming: `update` took that long and nothing shows it.
    /// Returned when they took longer than `least_us`.
    pub fn count_updates_without_frame(&mut self, least_us: u64) -> Option<SlowFrame> {
        let updates = self.runtime.take_update_costs();
        let held = updates.total_us;
        if held <= least_us.min(self.slow.found.budget_us) {
            return None;
        }
        self.slow.found.over_budget += u64::from(held > self.slow.found.budget_us);
        let told = without_frame(updates, self.runtime.clock().now_ms());
        if self.slow.found.wants(held) {
            self.slow.found.keep(told.clone());
        }
        (held > least_us).then_some(told)
    }

    /// `Runtime::record_updates`, which through `runtime_mut` would ask for a frame.
    pub fn record_updates(&mut self, on: bool) {
        self.runtime.record_updates(on);
    }

    /// `Runtime::take_update_records`; asks for no frame either, so a window can take them before it sleeps.
    pub fn take_update_records(&mut self) -> Vec<UpdateRecord> {
        self.runtime.take_update_records()
    }

    /// Leaves out of the next frame what the updates and views since the last one cost.
    pub(crate) fn forget_spent(&mut self) {
        self.runtime.take_update_costs();
        self.runtime.take_view_builds();
        self.updates_pending = UpdateCosts::default();
        self.views_reported_us = self.runtime.view_us();
    }

    /// The stages of the frame counted last; zeros when a frame made before was only shown again.
    pub fn counted_stages(&self) -> Stages {
        self.slow.counted.stages
    }

    fn count(&mut self, held_us: u64, end: FrameEnd) {
        let found = &mut self.slow.found;
        found.frames += 1;
        found.over_budget += u64::from(held_us > found.budget_us);
        found.unchanged += u64::from(end == FrameEnd::Unchanged);
    }
}

fn without_frame(updates: UpdateCosts, at_ms: u64) -> SlowFrame {
    let frame = SlowFrame {
        at_ms,
        end: FrameEnd::NoFrame,
        work_us: 0,
        blame: Stage::Update,
        message: String::new(),
        hint: String::new(),
        stages: Stages {
            update_us: updates.total_us,
            ..Stages::default()
        },
        painted: None,
        updates: updates.count,
        slowest_update: updates.slowest,
        views: Vec::new(),
        nodes: 0,
        commands: 0,
        kept: Kept::default(),
        heaviest: None,
        causes: FrameCauses::default(),
    };
    frame.told()
}
