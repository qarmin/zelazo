//! The frames a window showed since a client last asked (`window` with `frames: true`): when each came and where its
//! time went, so a transition that stutters in a real window is found by numbers, as a tape finds one that moves
//! otherwise in the harness.

use std::{
    collections::{BTreeMap, VecDeque},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use web_time::Instant;
use zelazo_test::{FrameCauses, Stages};

/// Frames kept at most: ten seconds at 60 a second; older ones are dropped and counted.
const KEPT: usize = 600;
/// How many times `KEPT` frames the summary holds before it stops counting.
const SUMMARY_KEPT_TURNS: usize = 10;
/// Causes named in a summary line.
const SUMMARY_CAUSES: usize = 4;
const MICROS_PER_MS: f64 = 1000.0;

/// One presented frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Why it was drawn: `system` when the window asked for its picture again (new, uncovered, the overlay).
    #[serde(default)]
    pub causes: FrameCauses,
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
    /// How many of the frames each cause had a part in (`FrameCauses::labels`): what keeps an idle window busy.
    #[serde(default)]
    pub causes: BTreeMap<String, usize>,
    pub records: Vec<FrameRecord>,
}

#[derive(Debug, Default)]
pub(crate) struct FrameLog {
    records: VecDeque<FrameRecord>,
    dropped: u64,
    asked_again: bool,
    /// Why the frame with the painter was drawn.
    drawing: FrameCauses,
    /// The frames since the last summary line, and when it was written.
    pending: Vec<FrameRecord>,
    summary_from: Option<Instant>,
}

impl FrameLog {
    /// Whether the frame just shown asked for the next one at once (an animation runs); the next record says so.
    pub(crate) fn asked_again(&mut self, again: bool) {
        self.asked_again = again;
    }

    pub(crate) fn after_idle(&self) -> bool {
        !self.asked_again
    }

    pub(crate) fn drawn_for(&mut self, causes: FrameCauses) {
        self.drawing = causes;
    }

    pub(crate) fn take_causes(&mut self) -> FrameCauses {
        std::mem::take(&mut self.drawing)
    }

    /// Keeps the record of a frame; `summed` for the summary lines too.
    pub(crate) fn push(&mut self, record: FrameRecord, summed: bool) {
        if self.records.len() == KEPT {
            self.records.pop_front();
            self.dropped += 1;
        }
        if summed && self.pending.len() < KEPT * SUMMARY_KEPT_TURNS {
            self.pending.push(record.clone());
        }
        self.records.push_back(record);
    }

    /// One line about the frames since the last one when `every` has passed (`WindowOptions::frame_summary`): how
    /// many, how many came late, and what each stage cost on average and at worst, so a stutter on a device is a
    /// number in its log.
    pub(crate) fn summary_due(&mut self, every: Duration, now: Instant) -> Option<String> {
        let from = *self.summary_from.get_or_insert(now);
        if now.duration_since(from) < every {
            return None;
        }
        self.summary_from = Some(now);
        summary_line(&std::mem::take(&mut self.pending))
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
            causes: count_causes(&records),
            records,
        }
    }
}

fn count_causes(records: &[FrameRecord]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for label in records.iter().flat_map(|record| record.causes.labels()) {
        *counts.entry(label).or_insert(0) += 1;
    }
    counts
}

/// The causes most frames had, the most frequent first.
fn main_causes(records: &[FrameRecord]) -> String {
    let mut counts: Vec<(String, usize)> = count_causes(records).into_iter().collect();
    counts.sort_by_key(|(_, frames)| std::cmp::Reverse(*frames));
    counts.truncate(SUMMARY_CAUSES);
    let causes = counts.into_iter().map(|(cause, frames)| format!("{cause} {frames}"));
    causes.collect::<Vec<_>>().join(", ")
}

fn summary_line(records: &[FrameRecord]) -> Option<String> {
    if records.is_empty() {
        return None;
    }
    let mut intervals: Vec<u64> = records
        .iter()
        .filter(|record| !record.after_idle)
        .filter_map(|record| record.interval_us)
        .collect();
    intervals.sort_unstable();
    let median = intervals.get(intervals.len() / 2).copied().unwrap_or(0);
    let late = intervals.iter().filter(|interval| **interval * 2 > median * 3).count();
    let slowest = intervals.last().copied().unwrap_or(0);
    let ms = |micros: f64| micros / MICROS_PER_MS;
    let stage = |name: &str, pick: &dyn Fn(&FrameRecord) -> u64| {
        let total: u64 = records.iter().map(pick).sum();
        let worst = records.iter().map(pick).max().unwrap_or(0);
        format!(
            "{name} {:.2}/{:.2}",
            ms(total as f64 / records.len() as f64),
            ms(worst as f64)
        )
    };
    let gpu = records.iter().filter_map(|record| record.gpu_us).collect::<Vec<_>>();
    let gpu_text = if gpu.is_empty() {
        String::new()
    } else {
        let worst = gpu.iter().max().copied().unwrap_or(0);
        format!(
            " gpu {:.2}/{:.2}",
            ms(gpu.iter().sum::<u64>() as f64 / gpu.len() as f64),
            ms(worst as f64)
        )
    };
    let uploaded: u64 = records.iter().map(|record| record.uploaded_bytes).sum();
    Some(format!(
        "{} frames, {late} late, interval median {:.1} ms slowest {:.1} ms; ms avg/max: {} {} {} {} {} {} {}{gpu_text}; uploaded {} KiB; drawn for: {}",
        records.len(),
        ms(median as f64),
        ms(slowest as f64),
        stage("update", &|record| record.stages.update_us),
        stage("view", &|record| record.stages.view_us),
        stage("layout", &|record| record.stages.layout_us),
        stage("scene", &|record| record.stages.scene_us),
        stage("raster", &|record| record.stages.raster_us),
        stage("paint", &|record| record.paint_us),
        stage("present", &|record| record.present_us),
        uploaded / 1024,
        main_causes(records),
    ))
}

#[cfg(test)]
mod tests {
    use zelazo_test::Reason;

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
            causes: FrameCauses::default(),
        }
    }

    #[test]
    fn a_frame_after_a_missed_refresh_is_late_one_after_a_pause_is_not_and_asking_starts_anew() {
        let mut log = FrameLog::default();
        log.push(
            FrameRecord {
                after_idle: true,
                ..frame(0, Some(800))
            },
            false,
        );
        for (index, interval) in [16, 17, 16, 33, 16].into_iter().enumerate() {
            log.push(frame(16 * (index as u64 + 1), Some(interval)), false);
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
            log.push(frame(at_ms, Some(16)), false);
        }
        let pacing = log.take();
        assert_eq!((pacing.frames, pacing.dropped_records), (KEPT, 5));
        assert_eq!(pacing.records[0].at_ms, 5);
    }

    #[test]
    fn a_summary_comes_once_per_period_and_counts_the_late_frames() {
        let mut log = FrameLog::default();
        let start = Instant::now();
        for index in 0..10 {
            let mut record = frame(index * 16, Some(if index == 5 { 50 } else { 16 }));
            record.causes.add_reason(Reason::Pointer);
            if index > 3 {
                record.causes.add_reason(Reason::Caret);
            }
            log.push(record, true);
        }
        assert!(log.summary_due(Duration::from_secs(5), start).is_none());
        let line = log
            .summary_due(Duration::from_secs(5), start + Duration::from_secs(6))
            .unwrap();
        assert!(line.starts_with("10 frames, 1 late"), "{line}");
        assert!(line.ends_with("drawn for: pointer 10, caret 6"), "{line}");
        assert!(
            log.summary_due(Duration::from_secs(5), start + Duration::from_secs(12))
                .is_none()
        );
    }
}
