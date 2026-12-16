//! The delay profile of the example's save service: how long an answer takes and how often it is an error.

use std::{
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
    time::Duration,
};

const PERMILLE: u32 = 1000;

/// A new `Settings` starts with the profile `--latency` and `--fail-rate` set once at start.
static LATENCY_MS: AtomicU64 = AtomicU64::new(0);
static FAIL_PERMILLE: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub latency_ms: u64,
    /// Requests answered with an error, in thousandths.
    pub fail_permille: u32,
}

impl Profile {
    pub fn new(latency_ms: u64, fail_rate: f64) -> Option<Self> {
        if !(0.0..=1.0).contains(&fail_rate) {
            return None;
        }
        Some(Self {
            latency_ms,
            fail_permille: (fail_rate * f64::from(PERMILLE)).round() as u32,
        })
    }

    pub fn current() -> Self {
        Self {
            latency_ms: LATENCY_MS.load(Ordering::Relaxed),
            fail_permille: FAIL_PERMILLE.load(Ordering::Relaxed),
        }
    }

    pub fn make_current(self) {
        LATENCY_MS.store(self.latency_ms, Ordering::Relaxed);
        FAIL_PERMILLE.store(self.fail_permille, Ordering::Relaxed);
    }

    pub fn latency(self) -> Duration {
        Duration::from_millis(self.latency_ms)
    }

    /// Whether the `attempt`-th request fails; a hash of the number, so a run repeats exactly.
    pub fn fails(self, attempt: u32) -> bool {
        let mut x = u64::from(attempt).wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        (x % u64::from(PERMILLE)) < u64::from(self.fail_permille)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_failure_share_follows_the_rate_and_repeats() {
        let profile = Profile::new(0, 0.25).unwrap();
        let failed = (0..4000).filter(|attempt| profile.fails(*attempt)).count();
        assert!((800..1200).contains(&failed), "{failed} of 4000");
        assert_eq!(profile.fails(7), profile.fails(7));
        assert!(!(0..100).any(|attempt| Profile::default().fails(attempt)));
        assert!((0..100).all(|attempt| Profile::new(0, 1.0).unwrap().fails(attempt)));
    }

    #[test]
    fn the_rate_is_kept_in_thousandths() {
        assert_eq!(
            Profile::new(300, 0.5),
            Some(Profile {
                latency_ms: 300,
                fail_permille: 500
            })
        );
    }

    #[test]
    fn a_rate_outside_zero_to_one_is_refused() {
        assert_eq!(Profile::new(10, 1.5), None);
        assert_eq!(Profile::new(10, -0.1), None);
    }
}
