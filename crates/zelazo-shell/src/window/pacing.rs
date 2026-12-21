//! A ceiling on the frame rate: a frame owed sooner than one interval after the last one waits until then, and whatever
//! changed meanwhile goes into that one frame. The interval is the application's (`WindowOptions::max_frame_rate`),
//! and at least most of the monitor's refresh interval: a present that does not wait for the display (the CPU
//! renderer's pixel buffer, DirectX 12 when a frame changes nothing on screen) let an animation draw 800 frames a
//! second on Windows. `ZELAZO_MAX_FPS=0` lifts both, for measurements.

use std::time::Duration;

use web_time::Instant;

/// The share of the refresh interval a frame waits at least: less than all of it, so a present that does wait for
/// the display (and returns a little before its interval ends) is never held past the next refresh.
const DISPLAY_SHARE: f64 = 0.9;
const MILLIHERTZ: f64 = 1000.0;

#[derive(Debug, Default)]
pub(super) struct Pacing {
    interval: Option<Duration>,
    display: Option<Duration>,
    lifted: bool,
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
            lifted: max_frame_rate == Some(0),
            ..Self::default()
        }
    }

    /// The refresh rate of the monitor the window is on, when the system says it.
    pub fn follow_display(&mut self, millihertz: Option<u32>) {
        self.display = millihertz
            .filter(|&rate| rate > 0 && !self.lifted)
            .map(|rate| Duration::from_secs_f64(MILLIHERTZ / f64::from(rate) * DISPLAY_SHARE));
    }

    /// Whether a frame owed at `now` must wait; it then remembers until when.
    pub fn holds(&mut self, now: Instant) -> bool {
        let gap = self.interval.max(self.display);
        let next = gap.zip(self.last).map(|(gap, last)| last + gap);
        self.due = next.filter(|&next| now < next);
        self.due.is_some()
    }

    /// The next frame may come at once, whatever the ceiling says.
    #[cfg(target_family = "wasm")]
    pub fn release(&mut self) {
        self.last = None;
        self.due = None;
    }

    /// A frame was built at `now`.
    pub fn built(&mut self, now: Instant) {
        self.last = Some(now);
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

    #[test]
    fn a_frame_waits_most_of_the_monitors_refresh_interval_unless_the_ceiling_is_lifted() {
        let mut pacing = Pacing::new(None);
        pacing.follow_display(Some(60_000));
        let start = Instant::now();
        pacing.built(start);
        assert!(pacing.holds(start + Duration::from_millis(1)));
        assert_eq!(pacing.due(), Some(start + Duration::from_secs_f64(0.015)));
        assert!(
            !pacing.holds(start + Duration::from_millis(16)),
            "a present that waited for the display is not held"
        );

        let mut slower = Pacing::new(Some(30));
        slower.follow_display(Some(60_000));
        slower.built(start);
        assert!(
            slower.holds(start + Duration::from_millis(20)),
            "the application's lower ceiling wins"
        );

        let mut lifted = Pacing::new(Some(0));
        lifted.follow_display(Some(60_000));
        lifted.built(start);
        assert!(!lifted.holds(start + Duration::from_millis(1)));
        pacing.follow_display(None);
        assert!(
            !pacing.holds(start + Duration::from_millis(1)),
            "an unknown refresh rate holds nothing"
        );
    }
}
