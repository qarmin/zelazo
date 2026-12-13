//! The frames a window showed since a client last asked (`window` with `frames: true`): when each came and where its
//! time went, so a transition that stutters in a real window is found by numbers, as a tape finds one that moves
//! otherwise in the harness.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use zelazo_test::Stages;

/// Frames kept at most: ten seconds at 60 a second; older ones are dropped and counted.
const KEPT: usize = 600;

/// One presented frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameRecord {
    /// The application clock when it was shown.
    pub at_ms: u64,
    /// Since the frame before it was shown, vsync included; `None` for the first frame of the window.
    pub interval_us: Option<u64>,
    /// The frame before asked for no other: this one ends a pause (an input, a timer), so its interval is no
    /// measure of pacing.
    pub after_idle: bool,
    pub stages: Stages,
    pub paint_us: u64,
    pub present_us: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_us: Option<u64>,
    pub uploaded_bytes: u64,
}

/// What `window` with `frames: true` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FramePacing {
    pub frames: usize,
    /// Frames shown but no longer kept.
    pub dropped_records: u64,
    pub median_interval_us: Option<u64>,
    pub slowest_interval_us: Option<u64>,
    /// Frames that came more than one and a half median intervals after the one before: a missed refresh. The
    /// median and the late frames leave out frames after a pause.
    pub late_frames: usize,
    pub records: Vec<FrameRecord>,
}

#[derive(Debug, Default)]
pub(crate) struct FrameLog {
    records: VecDeque<FrameRecord>,
    dropped: u64,
    asked_again: bool,
}

impl FrameLog {
    /// Whether the frame just shown asked for the next one at once (an animation runs); the next record says so.
    pub(crate) fn asked_again(&mut self, again: bool) {
        self.asked_again = again;
    }

    pub(crate) fn after_idle(&self) -> bool {
        !self.asked_again
    }

    pub(crate) fn push(&mut self, record: FrameRecord) {
        if self.records.len() == KEPT {
            self.records.pop_front();
            self.dropped += 1;
        }
        self.records.push_back(record);
    }

    /// Everything since the last call, which starts the log anew.
    pub(crate) fn take(&mut self) -> FramePacing {
        let records: Vec<FrameRecord> = self.records.drain(..).collect();
        let dropped_records = std::mem::take(&mut self.dropped);
        let mut intervals: Vec<u64> = records
            .iter()
            .filter(|record| !record.after_idle)
            .filter_map(|record| record.interval_us)
            .collect();
        intervals.sort_unstable();
        let median_interval_us = intervals.get(intervals.len() / 2).copied();
        let late_frames = median_interval_us.map_or(0, |median| {
            intervals.iter().filter(|interval| **interval * 2 > median * 3).count()
        });
        FramePacing {
            frames: records.len(),
            dropped_records,
            median_interval_us,
            slowest_interval_us: intervals.last().copied(),
            late_frames,
            records,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(at_ms: u64, interval_ms: Option<u64>) -> FrameRecord {
        FrameRecord {
            at_ms,
            interval_us: interval_ms.map(|ms| ms * 1000),
            after_idle: false,
            stages: Stages::default(),
            paint_us: 100,
            present_us: 50,
            gpu_us: None,
            uploaded_bytes: 0,
        }
    }

    #[test]
    fn a_frame_after_a_missed_refresh_is_late_one_after_a_pause_is_not_and_asking_starts_anew() {
        let mut log = FrameLog::default();
        log.push(FrameRecord {
            after_idle: true,
            ..frame(0, Some(800))
        });
        for (index, interval) in [16, 17, 16, 33, 16].into_iter().enumerate() {
            log.push(frame(16 * (index as u64 + 1), Some(interval)));
        }
        let pacing = log.take();
        assert_eq!(pacing.frames, 6);
        assert_eq!(pacing.median_interval_us, Some(16_000));
        assert_eq!(pacing.slowest_interval_us, Some(33_000));
        assert_eq!(pacing.late_frames, 1);
        assert_eq!(log.take().frames, 0);
    }

    #[test]
    fn only_the_newest_frames_are_kept_and_the_rest_counted() {
        let mut log = FrameLog::default();
        for at_ms in 0..KEPT as u64 + 5 {
            log.push(frame(at_ms, Some(16)));
        }
        let pacing = log.take();
        assert_eq!((pacing.frames, pacing.dropped_records), (KEPT, 5));
        assert_eq!(pacing.records[0].at_ms, 5);
    }
}
