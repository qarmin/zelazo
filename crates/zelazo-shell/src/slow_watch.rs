//! What a window says by itself about its time: frames that held it for long, and frames built over and over that
//! change nothing. Without any setting only what a user surely notices is logged, and seldom.

use std::{collections::BTreeSet, time::Duration};

use web_time::Instant;
use zelazo_test::{FrameCauses, Reason, SlowFrame};

use crate::options::{SlowFrameWatch, WindowOptions};

pub(crate) const SLOW_FRAME_ENV: &str = "ZELAZO_SLOW_FRAME";
/// Long enough that a slow device or a debug build that merely stutters keeps its log clean.
const UNASKED: Duration = Duration::from_millis(250);
/// At most one line in this time when nobody asked for them.
const SELDOM: Duration = Duration::from_secs(5);
/// So many frames without a change within `WASTE_WITHIN` are told of.
const WASTED: usize = 100;
const WASTE_WITHIN: Duration = Duration::from_secs(10);
/// Different causes of wasted frames told of in one run.
const WASTES_TOLD: usize = 4;

#[derive(Debug)]
pub(crate) struct SlowWatch {
    threshold: Duration,
    report: Option<fn(&SlowFrame)>,
    /// Somebody asked: every slow frame is told of, the first of the window too.
    asked: bool,
    said: Option<Instant>,
    /// Slow frames passed over since then.
    unsaid: u64,
    waste: Waste,
}

#[derive(Debug, Default)]
struct Waste {
    from: Option<Instant>,
    frames: usize,
    told: BTreeSet<String>,
}

impl SlowWatch {
    pub(crate) fn wanted(options: &WindowOptions) -> Self {
        Self::new(options.slow_frame, std::env::var(SLOW_FRAME_ENV).ok().as_deref())
    }

    fn new(asked: Option<SlowFrameWatch>, variable: Option<&str>) -> Self {
        let from_variable = variable.and_then(|text| {
            let threshold = text.trim().parse().ok().map(Duration::from_millis);
            if threshold.is_none() {
                log::warn!("{SLOW_FRAME_ENV}={text} is not a number of milliseconds");
            }
            threshold
        });
        let threshold = from_variable.or(asked.map(|watch| watch.threshold));
        let off = from_variable == Some(Duration::ZERO);
        Self {
            threshold: if off {
                Duration::MAX
            } else {
                threshold.unwrap_or(UNASKED)
            },
            report: asked.map(|watch| watch.report),
            asked: threshold.is_some(),
            said: None,
            unsaid: 0,
            waste: Waste::default(),
        }
    }

    /// `ZELAZO_SLOW_FRAME=0` silences all that is told of time.
    pub(crate) fn is_on(&self) -> bool {
        self.threshold != Duration::MAX
    }

    pub(crate) fn threshold_us(&self) -> u64 {
        u64::try_from(self.threshold.as_micros()).unwrap_or(u64::MAX)
    }

    /// Whether a frame that held the window for `held_us` is told of; opening a window takes its time and has a report
    /// of its own.
    pub(crate) fn wants(&self, held_us: u64, first: bool) -> bool {
        held_us > self.threshold_us() && (self.asked || !first)
    }

    /// Hands the frame to the application's function, or returns the line to log.
    pub(crate) fn tell(&mut self, frame: &SlowFrame, now: Instant) -> Option<String> {
        // The wait for a display that hides the window or is busy is nothing the application can shorten.
        if !self.asked && frame.work_us <= self.threshold_us() {
            return None;
        }
        if let Some(report) = self.report {
            report(frame);
            return None;
        }
        let soon = self.said.is_some_and(|said| now.duration_since(said) < SELDOM);
        if soon && !self.asked {
            self.unsaid += 1;
            return None;
        }
        self.said = Some(now);
        let more = match std::mem::take(&mut self.unsaid) {
            0 => String::new(),
            unsaid => format!(" ({unsaid} more since the last line)"),
        };
        Some(format!("slow: {frame}{more}"))
    }

    /// A frame came out as the one before it; the line to log when that goes on without the user doing anything.
    pub(crate) fn unchanged(&mut self, causes: &FrameCauses, now: Instant) -> Option<String> {
        let by_user = [
            Reason::Pointer,
            Reason::Keyboard,
            Reason::Scroll,
            Reason::Window,
            Reason::Clock,
        ];
        if causes.reasons.iter().any(|reason| by_user.contains(reason)) || !self.is_on() {
            return None;
        }
        let waste = &mut self.waste;
        let from = *waste.from.get_or_insert(now);
        if now.duration_since(from) > WASTE_WITHIN {
            waste.from = Some(now);
            waste.frames = 0;
        }
        waste.frames += 1;
        if waste.frames < WASTED {
            return None;
        }
        waste.from = None;
        waste.frames = 0;
        let causes = causes.to_string();
        if waste.told.len() >= WASTES_TOLD || !waste.told.insert(causes.clone()) {
            return None;
        }
        Some(format!(
            "{WASTED} frames within {} s were built and changed nothing on the screen, the last for {causes}; an update \
             that changes nothing the view reads returns Task::keep_view, and a timer nobody needs is cancelled",
            WASTE_WITHIN.as_secs()
        ))
    }
}

#[cfg(test)]
mod tests {
    use zelazo_test::{FrameEnd, Kept, Stage, Stages};

    use super::*;

    fn slow() -> SlowFrame {
        SlowFrame {
            at_ms: 0,
            end: FrameEnd::Shown,
            work_us: 300_000,
            blame: Stage::View,
            message: "a frame took 300.0 ms".to_owned(),
            hint: "hint".to_owned(),
            stages: Stages::default(),
            painted: None,
            updates: 0,
            slowest_update: None,
            views: Vec::new(),
            nodes: 1,
            commands: 1,
            kept: Kept::default(),
            heaviest: None,
            causes: FrameCauses::default(),
        }
    }

    #[test]
    fn unasked_only_long_frames_are_logged_and_seldom() {
        let mut watch = SlowWatch::new(None, None);
        assert!(!watch.wants(100_000, false));
        assert!(watch.wants(300_000, false));
        assert!(!watch.wants(300_000, true), "opening a window");
        let start = Instant::now();
        assert_eq!(watch.tell(&slow(), start).unwrap(), "slow: a frame took 300.0 ms; hint");
        assert_eq!(watch.tell(&slow(), start + Duration::from_secs(1)), None);
        let held_by_display = SlowFrame {
            work_us: 9000,
            blame: Stage::Present,
            ..slow()
        };
        assert_eq!(watch.tell(&held_by_display, start + Duration::from_secs(6)), None);
        let line = watch.tell(&slow(), start + Duration::from_secs(6)).unwrap();
        assert!(line.ends_with("(1 more since the last line)"), "{line}");
    }

    #[test]
    fn the_variable_sets_the_threshold_and_zero_silences_it() {
        let mut watch = SlowWatch::new(None, Some("20"));
        assert!(watch.wants(21_000, true));
        let now = Instant::now();
        assert!(watch.tell(&slow(), now).is_some());
        assert!(watch.tell(&slow(), now).is_some(), "every one when asked");
        assert!(!SlowWatch::new(None, Some("0")).wants(u64::MAX - 1, false));
        assert!(
            SlowWatch::new(None, Some("fast")).wants(300_000, false),
            "as without it"
        );
    }

    #[test]
    fn frames_that_change_nothing_are_told_of_once_per_cause_and_not_when_the_user_acts() {
        let mut watch = SlowWatch::new(None, None);
        let mut causes = FrameCauses::default();
        causes.add_reason(Reason::View);
        let start = Instant::now();
        let mut lines = |causes: &FrameCauses, every_ms: u64| {
            (0..300)
                .filter_map(|frame| watch.unchanged(causes, start + Duration::from_millis(frame * every_ms)))
                .collect::<Vec<_>>()
        };
        assert!(lines(&causes, 1000).is_empty(), "one a second is a clock");
        let told = lines(&causes, 16);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("the last for view"), "{told:?}");
        causes.add_reason(Reason::Pointer);
        assert!(lines(&causes, 16).is_empty());
    }
}
