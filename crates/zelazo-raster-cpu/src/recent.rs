//! What a renderer keeps from frame to frame, held to a number of bytes.

use std::hash::Hash;

use rustc_hash::FxHashMap;

/// What an entry costs besides its value, so that many empty ones are bounded too.
const ENTRY_BYTES: usize = 64;

/// How long and how much is kept.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Passes an entry nobody asks for survives at least; `None` keeps it while there is room.
    pub(crate) passes: Option<u64>,
    pub(crate) bytes: usize,
}

struct Entry<V> {
    value: V,
    bytes: usize,
    used: u64,
}

/// Values made once and asked for by every pass that draws them. Past the limit the ones the last two passes did not
/// ask for go, never those the screen shows: with nothing else to drop a new value is not kept, so a picture too many
/// costs itself every frame and not all the others too.
pub(crate) struct Recent<K, V> {
    limits: Limits,
    kept: FxHashMap<K, Entry<V>>,
    bytes: usize,
    pass: u64,
    swept: u64,
}

impl<K: Eq + Hash, V> Recent<K, V> {
    pub(crate) fn new(limits: Limits) -> Self {
        Self {
            limits,
            kept: FxHashMap::default(),
            bytes: 0,
            pass: 1,
            swept: 0,
        }
    }

    pub(crate) fn next_pass(&mut self) {
        self.pass += 1;
        if let Some(passes) = self.limits.passes
            && self.pass.is_multiple_of(passes)
        {
            self.drop_unused_since(self.pass.saturating_sub(passes));
        }
    }

    pub(crate) fn get(&mut self, key: &K) -> Option<&V> {
        let entry = self.kept.get_mut(key)?;
        entry.used = self.pass;
        Some(&entry.value)
    }

    /// Keeps `value`, which takes `bytes`, if there is room. One value larger than the whole limit is kept when nothing
    /// of the screen is.
    pub(crate) fn insert(&mut self, key: K, value: V, bytes: usize) {
        let bytes = bytes + ENTRY_BYTES;
        if self.bytes + bytes > self.limits.bytes && self.swept != self.pass {
            self.swept = self.pass;
            self.drop_unused_since(self.pass - 1);
        }
        if self.bytes > self.limits.bytes {
            return;
        }
        let entry = Entry {
            value,
            bytes,
            used: self.pass,
        };
        self.bytes += bytes;
        if let Some(old) = self.kept.insert(key, entry) {
            self.bytes -= old.bytes;
        }
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    fn drop_unused_since(&mut self, pass: u64) {
        self.kept.retain(|_, entry| entry.used >= pass);
        self.bytes = self.kept.values().map(|entry| entry.bytes).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: usize = 10_000;

    fn recent(passes: Option<u64>) -> Recent<usize, usize> {
        Recent::new(Limits { passes, bytes: LIMIT })
    }

    /// Asks for `keys` in a pass of its own, each worth `bytes`; how many had to be made.
    fn pass(recent: &mut Recent<usize, usize>, keys: std::ops::Range<usize>, bytes: usize) -> usize {
        recent.next_pass();
        keys.filter(|key| {
            let made = recent.get(key).is_none();
            if made {
                recent.insert(*key, *key, bytes);
            }
            made
        })
        .count()
    }

    #[test]
    fn what_passes_by_never_grows_past_the_limit() {
        let mut recent = recent(None);
        for step in 0..1000 {
            pass(&mut recent, step * 3..step * 3 + 3, 500);
            assert!(recent.bytes <= LIMIT + 500 + ENTRY_BYTES, "{}", recent.bytes);
        }
        for step in 0..1000 {
            pass(&mut recent, step * 9..step * 9 + 9, 0);
        }
        assert!(
            recent.kept.len() <= LIMIT / ENTRY_BYTES + 1,
            "empty values are bounded too"
        );
    }

    #[test]
    fn a_screen_slightly_over_the_limit_makes_only_what_does_not_fit_again() {
        let mut recent = recent(Some(8));
        assert_eq!(pass(&mut recent, 0..12, 1000), 12);
        for _ in 0..40 {
            assert_eq!(pass(&mut recent, 0..12, 1000), 2);
        }
    }

    #[test]
    fn a_new_screen_takes_the_room_of_the_one_before() {
        let mut recent = recent(None);
        pass(&mut recent, 0..9, 1000);
        pass(&mut recent, 20..29, 1000);
        pass(&mut recent, 20..29, 1000);
        assert_eq!(pass(&mut recent, 20..29, 1000), 0);
    }

    #[test]
    fn a_value_larger_than_the_limit_is_kept_while_it_is_alone() {
        let mut recent = recent(Some(8));
        assert_eq!(pass(&mut recent, 0..1, LIMIT * 2), 1);
        assert_eq!(pass(&mut recent, 0..1, LIMIT * 2), 0);
    }

    #[test]
    fn what_nobody_asks_for_goes_after_its_passes() {
        let mut recent = recent(Some(8));
        pass(&mut recent, 0..3, 100);
        for _ in 0..16 {
            pass(&mut recent, 0..1, 100);
        }
        assert_eq!(recent.kept.len(), 1);
    }
}
