//! The application's time in a window: the wall time since the window opened, or a time that stands still.
use std::time::Duration;

use web_time::Instant;

pub(crate) struct WallClock {
    started: Instant,
    frozen_at_ms: Option<u64>,
}

impl WallClock {
    pub(crate) fn start() -> Self {
        Self {
            started: Instant::now(),
            frozen_at_ms: None,
        }
    }

    pub(crate) fn now_ms(&self) -> u64 {
        let running = || u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.frozen_at_ms.unwrap_or_else(running)
    }

    /// A request moved the application's clock ahead of this one, which goes on from there instead of back.
    pub(crate) fn catch_up(&mut self, application_ms: u64) {
        let ahead = application_ms.saturating_sub(self.now_ms());
        match &mut self.frozen_at_ms {
            Some(at_ms) => *at_ms += ahead,
            None => self.rewind(ahead),
        }
    }

    /// A frozen clock moves only in `catch_up`; thawed, it runs on from where it stood.
    pub(crate) fn set_frozen(&mut self, frozen: bool) {
        match (frozen, self.frozen_at_ms) {
            (true, None) => self.frozen_at_ms = Some(self.now_ms()),
            (false, Some(at_ms)) => {
                self.frozen_at_ms = None;
                self.started = Instant::now();
                self.rewind(at_ms);
            }
            _ => {}
        }
    }

    /// When the wall reaches that moment of the clock; never while it is frozen.
    pub(crate) fn deadline(&self, at_ms: u64) -> Option<Instant> {
        self.frozen_at_ms
            .is_none()
            .then(|| self.started + Duration::from_millis(at_ms))
    }

    fn rewind(&mut self, by_ms: u64) {
        if let Some(earlier) = self.started.checked_sub(Duration::from_millis(by_ms)) {
            self.started = earlier;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread::sleep;

    use super::*;

    #[test]
    fn a_frozen_clock_moves_only_when_the_application_clock_does_and_thaws_where_it_stood() {
        let mut clock = WallClock::start();
        clock.catch_up(1000);
        assert!((1000..1500).contains(&clock.now_ms()), "{}", clock.now_ms());
        assert!(clock.deadline(2000).is_some());

        clock.set_frozen(true);
        let frozen = clock.now_ms();
        sleep(Duration::from_millis(20));
        assert_eq!(clock.now_ms(), frozen);
        assert!(clock.deadline(frozen + 10).is_none(), "nothing comes due by waiting");
        clock.catch_up(frozen + 250);
        assert_eq!(clock.now_ms(), frozen + 250);
        clock.catch_up(frozen);
        assert_eq!(clock.now_ms(), frozen + 250, "never back");

        clock.set_frozen(false);
        sleep(Duration::from_millis(20));
        let thawed = clock.now_ms();
        assert!(
            (frozen + 270..frozen + 750).contains(&thawed),
            "{thawed} after {frozen}"
        );
    }
}
