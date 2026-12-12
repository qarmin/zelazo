//! An optional ceiling on the frame rate (`WindowOptions::max_frame_rate`): a frame owed sooner than one interval
//! after the last one waits until then, and whatever changed meanwhile goes into that one frame.

use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub(super) struct Pacing {
    interval: Option<Duration>,
    last: Option<Instant>,
    /// When a frame held back may be built.
    due: Option<Instant>,
}

impl Pacing {
    pub fn new(max_frame_rate: Option<u32>) -> Self {
        Self {
            interval: max_frame_rate
                .filter(|&rate| rate > 0)
                .map(|rate| Duration::from_secs(1) / rate),
            ..Self::default()
        }
    }

    /// Whether a frame owed at `now` must wait; it then remembers until when.
    pub fn holds(&mut self, now: Instant) -> bool {
        let next = self.interval.zip(self.last).map(|(interval, last)| last + interval);
        self.due = next.filter(|&next| now < next);
        self.due.is_some()
    }

    /// A frame was built at `now`.
    pub fn built(&mut self, now: Instant) {
        if self.interval.is_some() {
            self.last = Some(now);
        }
        self.due = None;
    }

    /// When the frame held back may be built; `None` when none waits.
    pub fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Whether a frame held back still has to wait at `now`.
    pub fn waiting(&self, now: Instant) -> bool {
        self.due.is_some_and(|due| now < due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_ceiling_nothing_waits() {
        let mut pacing = Pacing::new(None);
        let now = Instant::now();
        pacing.built(now);
        assert!(!pacing.holds(now));
        assert_eq!(pacing.due(), None);
    }

    #[test]
    fn a_frame_owed_within_the_interval_waits_until_it_ends() {
        let mut pacing = Pacing::new(Some(20));
        let start = Instant::now();
        assert!(!pacing.holds(start), "the first frame never waits");
        pacing.built(start);
        let soon = start + Duration::from_millis(10);
        assert!(pacing.holds(soon));
        assert_eq!(pacing.due(), Some(start + Duration::from_millis(50)));
        assert!(pacing.waiting(soon));
        let later = start + Duration::from_millis(50);
        assert!(!pacing.waiting(later));
        assert!(!pacing.holds(later));
        pacing.built(later);
        assert_eq!(pacing.due(), None);
    }
}
