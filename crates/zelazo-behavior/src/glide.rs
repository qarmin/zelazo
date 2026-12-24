//! Motion after a finger lets go at speed (Qt `Flickable`): constant deceleration from the speed of the release,
//! inside the bounds, optionally coming to rest on a grid. A glide is a function of time alone, so a frame at any
//! moment of the application's clock shows the same position.

use std::collections::VecDeque;

/// How fast a glide slows down, in units of layout per second squared (`flickDeceleration`).
pub const DECELERATION: f64 = 1500.0;
/// The fastest release that counts, in units per second (`maximumFlickVelocity`).
pub const MAX_SPEED: f64 = 4096.0;
/// A release slower than this stops where it is, in units per second.
pub const MIN_SPEED: f64 = 75.0;
/// The moves of the last this many milliseconds give the speed of a release; a pointer that rested longer has none.
pub const SAMPLE_MS: u64 = 100;
/// How long a release without speed takes to settle on the grid.
pub const SETTLE_MS: f64 = 200.0;
/// The longest a page turned by a release takes to come to rest.
pub const PAGE_MS: f64 = 300.0;
/// A tap this soon after a box stopped moving under the finger (a pan let go, a glide at its end) clicks nothing in it:
/// the user meant to stop it (as egui does with `CLICK_BLOCK_SECONDS`).
pub const TAP_BLOCK_MS: u64 = 100;

/// A position moving from `from` to `to` with a speed falling evenly, to zero at the end or, for a glide that runs
/// into an end of its bounds, to `arrival`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    from: f64,
    to: f64,
    start_ms: u64,
    duration_ms: f64,
    /// The speed at `to` as a share of the speed at `from`, 0 to 1.
    kept: f64,
}

impl Glide {
    /// The glide after a release at `position` with `speed` units per second, slowing by `deceleration`; the end is
    /// kept in `bounds` and put on the nearest multiple of `grid`. `None` when there is nowhere to go.
    pub fn fling(
        position: f64,
        speed: f64,
        deceleration: f64,
        (low, high): (f64, f64),
        grid: Option<f64>,
        now_ms: u64,
    ) -> Option<Self> {
        if !(position.is_finite() && speed.is_finite() && deceleration.is_finite() && deceleration > 0.0) {
            return None;
        }
        let speed = speed.clamp(-MAX_SPEED, MAX_SPEED);
        let reach = position + speed * speed.abs() / (2.0 * deceleration);
        let to = on_grid(reach, (low, high), grid);
        let travel = (to - position).abs();
        if travel < 0.5 || (to - position).signum() != speed.signum() {
            return Self::settle(position, (low, high), grid, now_ms);
        }
        // A shorter way (an end, a grid line before the reach) is gone over in the time that keeps the release speed.
        let seconds = 2.0 * travel / speed.abs().max((2.0 * deceleration * travel).sqrt());
        Some(Self {
            from: position,
            to,
            start_ms: now_ms,
            duration_ms: seconds * 1000.0,
            kept: 0.0,
        })
    }

    /// As [`Glide::fling`] without a grid, except that a release fast enough to pass an end of `bounds` slows down
    /// only as `deceleration` says and runs into that end at speed, which [`Glide::arrival`] gives: an elastic list
    /// bounces on from there.
    pub fn fling_through(
        position: f64,
        speed: f64,
        deceleration: f64,
        (low, high): (f64, f64),
        now_ms: u64,
    ) -> Option<Self> {
        let speed = speed.clamp(-MAX_SPEED, MAX_SPEED);
        let reach = position + speed * speed.abs() / (2.0 * deceleration);
        let end = if speed > 0.0 { high.max(low) } else { low };
        let past = if speed > 0.0 { reach > end } else { reach < end };
        let travel = (end - position).abs();
        if !position.is_finite() || !deceleration.is_finite() || deceleration <= 0.0 || !past || travel < 0.5 {
            return Self::fling(position, speed, deceleration, (low, high), None, now_ms);
        }
        let arriving = (speed * speed - 2.0 * deceleration * travel).max(0.0).sqrt();
        let seconds = (speed.abs() - arriving) / deceleration;
        Some(Self {
            from: position,
            to: end,
            start_ms: now_ms,
            duration_ms: seconds * 1000.0,
            kept: arriving / speed.abs(),
        })
    }

    /// The speed at the end, in units per second along the way it went: zero but for a glide that ran into an end.
    pub fn arrival(&self) -> f64 {
        if self.duration_ms <= 0.0 || self.kept == 0.0 {
            return 0.0;
        }
        let start_speed = 2.0 * (self.to - self.from) / (self.duration_ms / 1000.0) / (1.0 + self.kept);
        start_speed * self.kept
    }

    /// A short glide onto the grid and into the bounds after a release without speed; `None` when already there.
    pub fn settle(position: f64, bounds: (f64, f64), grid: Option<f64>, now_ms: u64) -> Option<Self> {
        if !position.is_finite() {
            return None;
        }
        let to = on_grid(position, bounds, grid);
        ((to - position).abs() > 1e-9).then_some(Self {
            from: position,
            to,
            start_ms: now_ms,
            duration_ms: SETTLE_MS,
            kept: 0.0,
        })
    }

    /// The glide after a release on a box that turns by pages of `page` units (Qt `SwipeView`, Android `ViewPager`):
    /// a release at speed goes on to the next page edge the way it moves, a slower one back to the nearest page. The
    /// way there keeps the release speed falling to zero, but takes no longer than [`PAGE_MS`]. `None` when already
    /// there.
    pub fn page(position: f64, speed: f64, page: f64, bounds: (f64, f64), now_ms: u64) -> Option<Self> {
        if !(position.is_finite() && speed.is_finite() && page.is_finite() && page > 0.0) {
            return Self::settle(position, bounds, None, now_ms);
        }
        if speed.abs() < MIN_SPEED {
            return Self::settle(position, bounds, Some(page), now_ms);
        }
        let pages = position / page;
        // A position a hair past an edge is on it: a release there turns no page.
        let edge = if speed > 0.0 {
            (pages - 1e-6).ceil()
        } else {
            (pages + 1e-6).floor()
        };
        let (low, high) = bounds;
        let to = (edge * page).clamp(low, high.max(low));
        let travel = (to - position).abs();
        if travel < 1e-9 {
            return None;
        }
        if (to - position).signum() != speed.signum() {
            return Self::settle(position, bounds, Some(page), now_ms);
        }
        let duration_ms = (2000.0 * travel / speed.abs().min(MAX_SPEED)).min(PAGE_MS);
        Some(Self {
            from: position,
            to,
            start_ms: now_ms,
            duration_ms,
            kept: 0.0,
        })
    }

    pub fn at(&self, now_ms: u64) -> f64 {
        if self.done(now_ms) {
            return self.to;
        }
        let elapsed = now_ms.saturating_sub(self.start_ms) as f64;
        let share = elapsed / self.duration_ms;
        // Even deceleration from the start speed to `kept` of it: the way gone is (2t - (1 - k) t^2) / (1 + k).
        let gone = (2.0 * share - (1.0 - self.kept) * share * share) / (1.0 + self.kept);
        self.from + (self.to - self.from) * gone
    }

    pub fn done(&self, now_ms: u64) -> bool {
        now_ms as f64 >= self.start_ms as f64 + self.duration_ms
    }

    /// The same glide `by` units further on, for a position that came to be counted from elsewhere.
    #[must_use]
    pub fn shifted(self, by: f64) -> Self {
        Self {
            from: self.from + by,
            to: self.to + by,
            ..self
        }
    }

    pub fn to(&self) -> f64 {
        self.to
    }

    /// The first moment of the clock at which the glide is over.
    pub fn end_ms(&self) -> u64 {
        self.start_ms + self.duration_ms.ceil() as u64
    }
}

fn on_grid(position: f64, (low, high): (f64, f64), grid: Option<f64>) -> f64 {
    let gridded = match grid {
        Some(step) if step.is_finite() && step > 0.0 => (position / step).round() * step,
        _ => position,
    };
    gridded.clamp(low, high.max(low))
}

/// The speed of a moving pointer, from its recent positions.
#[derive(Clone, Debug, Default)]
pub struct Velocity {
    samples: VecDeque<(u64, f64, f64)>,
}

impl Velocity {
    pub fn push(&mut self, now_ms: u64, x: f64, y: f64) {
        self.samples.push_back((now_ms, x, y));
        while self
            .samples
            .front()
            .is_some_and(|(at, _, _)| now_ms.saturating_sub(*at) > SAMPLE_MS)
        {
            self.samples.pop_front();
        }
    }

    /// Units per second on each axis at `now_ms`; zero when the pointer has rested for [`SAMPLE_MS`] or all its moves
    /// came at one moment.
    pub fn at(&self, now_ms: u64) -> (f64, f64) {
        let (Some(first), Some(last)) = (self.samples.front(), self.samples.back()) else {
            return (0.0, 0.0);
        };
        if now_ms.saturating_sub(last.0) > SAMPLE_MS || last.0 <= first.0 {
            return (0.0, 0.0);
        }
        let seconds = (last.0 - first.0) as f64 / 1000.0;
        ((last.1 - first.1) / seconds, (last.2 - first.2) / seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator, so a failing case can be replayed from its seed.
    struct Numbers(u64);

    impl Numbers {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }

        fn between(&mut self, low: f64, high: f64) -> f64 {
            low + (high - low) * self.next()
        }
    }

    #[test]
    fn a_free_fling_goes_as_far_as_the_speed_carries_and_stops_in_the_time_it_takes() {
        let glide = Glide::fling(100.0, 1500.0, DECELERATION, (0.0, 10_000.0), None, 1000);
        let glide = glide.unwrap();
        assert!((glide.to() - 850.0).abs() < 1e-9, "{}", glide.to());
        assert_eq!(glide.end_ms(), 2000);
        assert!((glide.at(1500) - (100.0 + 750.0 * 0.75)).abs() < 1e-9);
    }

    #[test]
    fn a_fling_through_an_end_slows_only_by_the_deceleration_and_arrives_at_speed() {
        // 1500 units/s with 1500 units/s^2 would go 750; the end is 400 away.
        let glide = Glide::fling_through(100.0, 1500.0, DECELERATION, (0.0, 500.0), 0).unwrap();
        let arriving = (1500.0_f64 * 1500.0 - 2.0 * DECELERATION * 400.0).sqrt();
        assert!((glide.arrival() - arriving).abs() < 1e-6, "{}", glide.arrival());
        assert_eq!(glide.to(), 500.0);
        let seconds = (1500.0 - arriving) / DECELERATION;
        assert_eq!(glide.end_ms(), (seconds * 1000.0).ceil() as u64);
        let early = (glide.at(10) - 100.0) / 0.010;
        assert!((early - 1500.0).abs() < 20.0, "it starts at the release speed: {early}");
        let back = Glide::fling_through(400.0, -1500.0, DECELERATION, (0.0, 500.0), 0).unwrap();
        assert!(back.arrival() < 0.0 && back.to() == 0.0);
        let short = Glide::fling_through(100.0, 300.0, DECELERATION, (0.0, 500.0), 0).unwrap();
        assert_eq!(short.arrival(), 0.0, "too slow to reach the end: an ordinary fling");
    }

    #[test]
    fn every_glide_moves_one_way_stays_in_bounds_and_ends_where_it_said() {
        for seed in 1..=2000_u64 {
            let mut numbers = Numbers(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let high = numbers.between(0.0, 5000.0);
            let position = numbers.between(0.0, high);
            let speed = numbers.between(-6000.0, 6000.0);
            let grid = (numbers.next() < 0.5).then(|| numbers.between(1.0, 80.0));
            let start = (numbers.next() * 1e6) as u64;
            let Some(glide) = Glide::fling(position, speed, DECELERATION, (0.0, high), grid, start) else {
                if let Some(step) = grid {
                    let on = on_grid(position, (0.0, high), Some(step));
                    assert!((on - position).abs() <= 1e-9, "seed {seed}: left off the grid");
                }
                continue;
            };
            let end = glide.to();
            assert!((0.0..=high).contains(&end), "seed {seed}: {end} outside 0..{high}");
            if let Some(step) = grid {
                let off = (end / step - (end / step).round()).abs();
                assert!(
                    off < 1e-9 || (end - high).abs() < 1e-9 || end.abs() < 1e-9,
                    "seed {seed}: {end} is off the grid of {step}"
                );
            }
            let mut last = position;
            let direction = (end - position).signum();
            for at in (start..=glide.end_ms() + 10).step_by(7) {
                let now = glide.at(at);
                assert!((now - last) * direction >= -1e-9, "seed {seed}: turned back at {at}");
                assert!(now.min(position) >= end.min(position) - 1e-9 && now.max(position) <= end.max(position) + 1e-9);
                last = now;
            }
            assert!(glide.done(glide.end_ms()));
            assert_eq!(glide.at(glide.end_ms()), end);
            assert!(
                glide.end_ms() - start <= 3000,
                "seed {seed}: a glide of {} ms",
                glide.end_ms() - start
            );
        }
    }

    #[test]
    fn a_glide_starts_at_the_speed_of_the_release() {
        let glide = Glide::fling(0.0, 1200.0, DECELERATION, (0.0, 100_000.0), None, 0).unwrap();
        let first_ms = glide.at(1);
        assert!((first_ms - 1.2).abs() < 0.01, "{first_ms}");
        let short = Glide::fling(0.0, 1200.0, DECELERATION, (0.0, 30.0), None, 0).unwrap();
        assert!(
            (short.at(1) - 1.2).abs() < 0.05,
            "an end in the way keeps the speed: {}",
            short.at(1)
        );
    }

    #[test]
    fn a_release_without_speed_settles_on_the_grid_or_stays() {
        assert_eq!(Glide::settle(40.0, (0.0, 100.0), None, 0), None);
        let settle = Glide::settle(44.0, (0.0, 100.0), Some(20.0), 0).unwrap();
        assert_eq!(settle.to(), 40.0);
        assert_eq!(settle.end_ms(), 200);
        assert_eq!(Glide::fling(10.0, f64::NAN, DECELERATION, (0.0, 100.0), None, 0), None);
    }

    #[test]
    fn the_speed_comes_from_the_last_tenth_of_a_second() {
        let mut velocity = Velocity::default();
        velocity.push(0, 0.0, 0.0);
        velocity.push(500, 0.0, 0.0);
        for step in 1..=5_u64 {
            velocity.push(500 + step * 16, 0.0, step as f64 * 16.0);
        }
        let (x, y) = velocity.at(580);
        assert_eq!(x, 0.0);
        assert!((y - 1000.0).abs() < 1e-9, "{y}");
        assert_eq!(velocity.at(700), (0.0, 0.0), "a pointer that rested has no speed");
        let mut still = Velocity::default();
        still.push(5, 1.0, 1.0);
        still.push(5, 9.0, 9.0);
        assert_eq!(still.at(5), (0.0, 0.0));
    }

    #[test]
    fn a_page_release_turns_one_page_the_way_it_moves_and_a_slow_one_goes_back() {
        let bounds = (0.0, 1200.0);
        let next = Glide::page(330.0, 900.0, 300.0, bounds, 0).unwrap();
        assert_eq!(next.to(), 600.0);
        assert!(next.end_ms() <= PAGE_MS as u64);
        assert_eq!(Glide::page(330.0, -900.0, 300.0, bounds, 0).unwrap().to(), 300.0);
        assert_eq!(
            Glide::page(570.0, MAX_SPEED * 4.0, 300.0, bounds, 0).unwrap().to(),
            600.0
        );
        assert_eq!(Glide::page(420.0, 10.0, 300.0, bounds, 0).unwrap().to(), 300.0);
        assert_eq!(Glide::page(460.0, -10.0, 300.0, bounds, 0).unwrap().to(), 600.0);
        assert_eq!(Glide::page(1150.0, 900.0, 300.0, bounds, 0).unwrap().to(), 1200.0);
        assert!(Glide::page(600.0, 900.0, 300.0, bounds, 0).is_none(), "on an edge");
        assert!(Glide::page(1200.0, 900.0, 300.0, bounds, 0).is_none(), "at the end");
    }
}
