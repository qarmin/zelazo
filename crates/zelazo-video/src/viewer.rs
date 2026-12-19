use std::collections::BTreeMap;

use web_time::Instant;

use crate::{
    hub::{Presented, Videos},
    showing::Showing,
};

/// One window's end of a [`Videos`] hub, made by [`Videos::viewer`]. Every window drawing the streams of one hub has
/// its own: each takes the frames it has not drawn yet and tells where it shows the streams, and producers hear what
/// all of them together want. Dropping it (the window closed) leaves the others.
pub struct Viewer {
    videos: Videos,
    id: u64,
}

impl Viewer {
    pub(crate) fn new(videos: Videos, id: u64) -> Self {
        Self { videos, id }
    }

    pub fn videos(&self) -> &Videos {
        &self.videos
    }

    /// Sources with a frame this window has not taken yet, in name order; taking them resets its list.
    pub fn take_changed(&self) -> Vec<String> {
        let taken: Vec<String> = {
            let mut inner = self.videos.lock();
            let inner = &mut *inner;
            let Some(viewing) = inner.viewers.get_mut(&self.id) else {
                return Vec::new();
            };
            let changed = std::mem::take(&mut viewing.changed);
            for source in &changed {
                if let Some(sequence) = inner.frames.get(source).map(|frame| frame.sequence) {
                    viewing.taken.insert(source.clone(), sequence);
                }
            }
            changed.into_iter().collect()
        };
        if !taken.is_empty() {
            self.videos.shared.taken.notify_all();
        }
        taken
    }

    pub fn has_changes(&self) -> bool {
        self.videos
            .lock()
            .viewers
            .get(&self.id)
            .is_some_and(|viewing| !viewing.changed.is_empty())
    }

    /// Set after every frame the window builds: the streams its display list draws on screen, with the sizes their
    /// pictures are drawn at. Streams left out are hidden in this window.
    pub fn set_showing(&self, showing: BTreeMap<String, Showing>) {
        let mut inner = self.videos.lock();
        let Some(viewing) = inner.viewers.get_mut(&self.id) else {
            return;
        };
        if viewing.showing.as_ref() != Some(&showing) {
            viewing.showing = Some(showing);
            // A stream this window stopped showing no longer waits for it to be taken.
            self.videos.shared.showing_changed.notify_all();
            self.videos.shared.taken.notify_all();
        }
    }

    /// Called right after the frame the window took the changed streams for reached the screen: the streams that
    /// frame shows count their frame as presented, those it hid do not.
    pub fn mark_presented(&self) {
        let mut inner = self.videos.lock();
        let inner = &mut *inner;
        let Some(viewing) = inner.viewers.get_mut(&self.id) else {
            return;
        };
        if viewing.taken.is_empty() {
            return;
        }
        let at = Instant::now();
        for (source, sequence) in std::mem::take(&mut viewing.taken) {
            if viewing.showing(&source).wanted() {
                let newer = inner
                    .presented
                    .get(&source)
                    .is_none_or(|last| last.sequence <= sequence);
                if newer {
                    inner.presented.insert(source.clone(), Presented { sequence, at });
                }
                inner.stats.entry(source).or_default().presented += 1;
            }
        }
        self.videos.shared.presented.notify_all();
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.videos.lock().viewers.remove(&self.id);
        self.videos.shared.showing_changed.notify_all();
        self.videos.shared.taken.notify_all();
    }
}

impl std::fmt::Debug for Viewer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Viewer").field("id", &self.id).finish_non_exhaustive()
    }
}
