use std::hash::Hash;

use rustc_hash::FxHashMap;

type Texts<S, V> = FxHashMap<S, FxHashMap<Box<str>, V>>;

/// New entries after which the end of a frame is a turn: a few frames of a page whose every text changes, few
/// enough to be let go while they are still in the processor's cache.
const TURN_AFTER: usize = 8192;

/// Bytes of new texts after which the end of a frame is a turn too: a page with one huge text that changes every
/// frame brings one entry a frame, and its shaped values would pile up for thousands of frames.
const TURN_AFTER_BYTES: usize = 1 << 18;

/// A cache of values by a small style key and a text. A lookup borrows the text, so a frame that finds everything in
/// the cache allocates nothing. It holds two generations: what was asked for since the last turn and what was
/// asked for before it. At a turn the old one is let go and the young one becomes the old one, so what a frame
/// keeps asking for stays and what it stopped asking for (a counter's last value) goes. A turn comes at the end of
/// a frame (`end_frame`) once enough new entries or bytes of new text came, which never takes from a frame what it shaped itself; a
/// cache that is told of no frames turns when the young generation holds `limit` entries.
pub struct TextCache<S, V> {
    young: Texts<S, V>,
    old: Texts<S, V>,
    young_len: usize,
    old_len: usize,
    limit: usize,
    /// Entries that came since the last turn, and the bytes of their texts.
    came: usize,
    came_bytes: usize,
    /// `end_frame` was called: the frames say when to turn.
    framed: bool,
}

impl<S: Hash + Eq + Clone, V: Clone> TextCache<S, V> {
    pub fn new(limit: usize) -> Self {
        Self {
            young: FxHashMap::default(),
            old: FxHashMap::default(),
            young_len: 0,
            old_len: 0,
            limit,
            came: 0,
            came_bytes: 0,
            framed: false,
        }
    }

    pub fn get(&mut self, style: &S, text: &str) -> Option<V> {
        if let Some(found) = self.young.get(style).and_then(|texts| texts.get(text)) {
            return Some(found.clone());
        }
        // Asked for again: it belongs to the young ones, which a turn does not let go.
        let (text, value) = self.old.get_mut(style)?.remove_entry(text)?;
        self.old_len -= 1;
        self.young.entry(style.clone()).or_default().insert(text, value.clone());
        self.young_len += 1;
        Some(value)
    }

    pub fn insert(&mut self, style: S, text: &str, value: V) {
        if self.place(style, text, value) {
            self.came += 1;
            self.came_bytes += text.len();
        }
    }

    /// A value the cache already holds under another key: it is found here too, and brings no turn nearer.
    pub fn insert_shared(&mut self, style: S, text: &str, value: V) {
        self.place(style, text, value);
    }

    fn place(&mut self, style: S, text: &str, value: V) -> bool {
        if !self.framed && (self.young_len >= self.limit || self.came_bytes >= TURN_AFTER_BYTES * 8) {
            self.turn();
        }
        let new = self
            .young
            .entry(style)
            .or_default()
            .insert(text.into(), value)
            .is_none();
        self.young_len += usize::from(new);
        new
    }

    /// A frame is over: what it asked for is in the young generation, and stays through a turn made now.
    pub fn end_frame(&mut self) {
        self.framed = true;
        if self.came >= TURN_AFTER || self.came_bytes >= TURN_AFTER_BYTES {
            self.turn();
        }
    }

    fn turn(&mut self) {
        self.old = std::mem::take(&mut self.young);
        self.old_len = self.young_len;
        self.young_len = 0;
        self.came = 0;
        self.came_bytes = 0;
    }

    pub fn clear(&mut self) {
        self.young.clear();
        self.old.clear();
        self.young_len = 0;
        self.old_len = 0;
        self.came = 0;
        self.came_bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.young_len + self.old_len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of `page` texts asked for in every round and a counter that is a new text each round.
    fn rounds(cache: &mut TextCache<u8, usize>, page: usize, rounds: usize, frames: bool) {
        for round in 0..rounds {
            for index in 0..page {
                let text = format!("page {index}");
                if cache.get(&0, &text).is_none() {
                    assert_eq!(round, 0, "{text} was let go in round {round}");
                    cache.insert(0, &text, index);
                }
                assert_eq!(cache.get(&0, &text), Some(index));
            }
            cache.insert(0, &format!("tick {round}"), round);
            if frames {
                cache.end_frame();
            }
        }
    }

    #[test]
    fn without_frames_what_is_asked_for_again_outlives_the_turns_and_what_is_not_goes() {
        let mut cache: TextCache<u8, usize> = TextCache::new(4);
        rounds(&mut cache, 3, 50, false);
        assert!(cache.len() <= 8, "{} entries", cache.len());
        assert_eq!(cache.get(&0, "tick 3"), None);
        assert_eq!(cache.get(&1, "page 0"), None, "another style is another entry");
        cache.clear();
        assert_eq!((cache.len(), cache.get(&0, "page 0")), (0, None));
    }

    #[test]
    fn with_frames_a_page_larger_than_any_limit_stays_and_what_is_not_asked_for_goes_after_two_turns() {
        let mut cache: TextCache<u8, usize> = TextCache::new(4);
        let page = TURN_AFTER + 100;
        // The first frame brings more than a turn's worth: the turn at its end keeps all of it.
        cache.insert(0, "once", 7);
        for _ in 0..3 {
            cache.end_frame();
        }
        assert_eq!(
            cache.get(&0, "once"),
            Some(7),
            "frames with few new entries turn nothing"
        );
        for round in 0..6 {
            for index in 0..page {
                let text = format!("page {index}");
                if cache.get(&0, &text).is_none() {
                    assert_eq!(round, 0, "{text} was let go in round {round}");
                    cache.insert(0, &text, index);
                }
            }
            // As many new texts a frame as two frames make a turn.
            for index in 0..TURN_AFTER / 2 {
                cache.insert(0, &format!("tick {round} {index}"), index);
            }
            cache.end_frame();
        }
        assert_eq!(cache.get(&0, "once"), None);
        assert_eq!(cache.get(&0, "tick 0 5"), None);
        assert_eq!(cache.get(&0, "page 5"), Some(5));
        assert!(cache.len() <= page + 2 * TURN_AFTER, "{} entries", cache.len());
        cache.insert(0, "late", 9);
        for _ in 0..3 {
            cache.end_frame();
        }
        assert_eq!(
            cache.get(&0, "late"),
            Some(9),
            "after a turn the count of new entries starts again"
        );
    }

    #[test]
    fn a_huge_text_new_every_frame_is_let_go_after_a_few_frames() {
        let mut cache: TextCache<u8, usize> = TextCache::new(1 << 16);
        let huge = TURN_AFTER_BYTES / 4;
        for frame in 0..100 {
            let text = format!("{frame:08}{}", "x".repeat(huge));
            cache.insert(0, &text, frame);
            assert_eq!(cache.get(&0, &text), Some(frame), "a frame keeps what it shaped itself");
            cache.end_frame();
        }
        assert!(cache.len() <= 8, "{} entries", cache.len());
    }
}
