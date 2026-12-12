use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Milliseconds the application believes have passed; shared by clones, moved only by `advance` and `set`.
/// A real shell advances it from the wall clock, tests advance it by hand, so logs and animations are reproducible.
#[derive(Clone, Debug, Default)]
pub struct Clock(Arc<AtomicU64>);

impl Clock {
    pub fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    pub fn advance(&self, milliseconds: u64) -> u64 {
        self.0.fetch_add(milliseconds, Ordering::SeqCst) + milliseconds
    }

    pub fn set(&self, milliseconds: u64) {
        self.0.store(milliseconds, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_one_time() {
        let clock = Clock::default();
        let other = clock.clone();
        assert_eq!(clock.advance(16), 16);
        assert_eq!(other.now_ms(), 16);
        other.set(1000);
        assert_eq!(clock.now_ms(), 1000);
    }
}
