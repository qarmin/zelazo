//! The way back to rest of something pulled past an end (a list's content, a dragged value): a critically damped
//! spring on the application's clock, as iOS and the egui and iced ports of the device application do.

use crate::Glide;

/// How fast the spring pulls back, per second; critically damped, so it settles without swinging past the end.
pub const SPRING_RATE: f64 = 18.0;
/// Closer to rest than this, in units of layout, the spring is done.
pub const SPRING_REST: f64 = 0.25;
/// No spring of a sane start runs longer than this; the bound only keeps a wild one from being searched forever.
const LONGEST_MS: u64 = 10_000;

/// An offset from rest that starts at `from` with `speed` (units per second) at `start_ms` and dies away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    start_ms: u64,
    from: f64,
    speed: f64,
    end_ms: u64,
}

impl Spring {
    pub fn new(from: f64, speed: f64, start_ms: u64) -> Self {
        let mut spring = Self {
            start_ms,
            from,
            speed,
            end_ms: start_ms,
        };
        spring.end_ms = (start_ms..start_ms.saturating_add(LONGEST_MS))
            .find(|&now| spring.settled(now))
            .unwrap_or(start_ms.saturating_add(LONGEST_MS));
        spring
    }

    /// `(from + (speed + rate * from) t) e^(-rate t)`.
    pub fn at(&self, now_ms: u64) -> f64 {
        let t = self.seconds(now_ms);
        (self.from + (self.speed + SPRING_RATE * self.from) * t) * (-SPRING_RATE * t).exp()
    }

    /// Past the furthest it goes, and closer than [`SPRING_REST`] to rest.
    pub fn settled(&self, now_ms: u64) -> bool {
        self.seconds(now_ms) * SPRING_RATE >= 1.0 && self.at(now_ms).abs() < SPRING_REST
    }

    /// The first moment of the clock at which it is settled.
    pub fn end_ms(&self) -> u64 {
        self.end_ms
    }

    fn seconds(&self, now_ms: u64) -> f64 {
        now_ms.saturating_sub(self.start_ms) as f64 / 1000.0
    }
}

/// Where a released value goes on the clock: a glide inside its bounds, or a spring back to `rest` from past an end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Travel {
    Glide(Glide),
    Back { rest: f64, spring: Spring },
}

impl Travel {
    pub fn at(&self, now_ms: u64) -> f64 {
        match self {
            Self::Glide(glide) => glide.at(now_ms),
            Self::Back { rest, .. } if self.done(now_ms) => *rest,
            Self::Back { rest, spring } => rest + spring.at(now_ms),
        }
    }

    pub fn done(&self, now_ms: u64) -> bool {
        match self {
            Self::Glide(glide) => glide.done(now_ms),
            Self::Back { spring, .. } => now_ms >= spring.end_ms(),
        }
    }

    pub fn end_ms(&self) -> u64 {
        match self {
            Self::Glide(glide) => glide.end_ms(),
            Self::Back { spring, .. } => spring.end_ms(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pulled_spring_comes_back_without_swinging_past_rest() {
        let spring = Spring::new(40.0, 0.0, 1000);
        let samples: Vec<f64> = (1000..1600).step_by(16).map(|now| spring.at(now)).collect();
        assert!(
            samples.windows(2).all(|pair| pair[1] <= pair[0] && pair[1] >= 0.0),
            "{samples:?}"
        );
        assert!(!spring.settled(1100) && spring.settled(spring.end_ms()) && !spring.settled(spring.end_ms() - 1));
        assert!((1300..1600).contains(&spring.end_ms()), "{}", spring.end_ms());
    }

    #[test]
    fn a_spring_at_rest_with_speed_goes_out_first_and_comes_back() {
        let spring = Spring::new(0.0, 500.0, 0);
        assert!(spring.at(40) > 5.0);
        assert!(spring.at(spring.end_ms()).abs() < SPRING_REST);
    }

    #[test]
    fn travel_back_ends_exactly_at_rest() {
        let back = Travel::Back {
            rest: 99.0,
            spring: Spring::new(-20.0, 0.0, 0),
        };
        assert!((back.at(50) - 99.0) < -1.0);
        assert_eq!(back.at(back.end_ms()), 99.0);
        assert!(back.done(back.end_ms()) && !back.done(back.end_ms() - 1));
    }
}
