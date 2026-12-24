//! The shown size of the newest frame of each video stream a view asks about, so a view can follow a stream's shape.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, PoisonError, atomic::Ordering},
};

use super::ViewCx;

/// Picture sizes by stream, and the streams a view asked about; both shared by every clone.
#[derive(Clone, Default)]
pub(super) struct Pictures {
    sizes: Arc<BTreeMap<String, (u32, u32)>>,
    read: Arc<Mutex<BTreeSet<String>>>,
}

impl Pictures {
    /// The same sizes, of which nothing is read yet.
    pub(super) fn unread(&self) -> Self {
        Self {
            sizes: Arc::clone(&self.sizes),
            ..Self::default()
        }
    }
}

impl ViewCx {
    /// The size the newest frame of the video stream `source` is shown at (turned as its orientation says), `None`
    /// before its first frame. A view that reads it is built again when that size changes, not for every frame: a
    /// box of the picture's shape, marks over a letterboxed camera (`picture_box`).
    pub fn picture_size(&self, source: &str) -> Option<(u32, u32)> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.pictures
            .read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(source.to_owned());
        self.pictures.sizes.get(source).copied()
    }

    /// The streams whose picture size any view has read so far.
    pub(crate) fn pictures_read(&self) -> Vec<String> {
        let read = self.pictures.read.lock().unwrap_or_else(PoisonError::into_inner);
        read.iter().cloned().collect()
    }

    /// Replaces the picture sizes; whether one a view read changed, so the view has to be built again.
    pub(crate) fn set_picture_sizes(&mut self, sizes: BTreeMap<String, (u32, u32)>) -> bool {
        if *self.pictures.sizes == sizes {
            return false;
        }
        let changed = {
            let read = self.pictures.read.lock().unwrap_or_else(PoisonError::into_inner);
            read.iter()
                .any(|source| self.pictures.sizes.get(source) != sizes.get(source))
        };
        self.pictures.sizes = Arc::new(sizes);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_size_a_view_read_and_that_changed_builds_the_view_again() {
        let mut cx = ViewCx::default();
        let sizes = |width| BTreeMap::from([("camera".to_owned(), (width, 90))]);
        assert!(!cx.set_picture_sizes(sizes(160)), "nobody read it yet");
        assert_eq!(cx.picture_size("camera"), Some((160, 90)));
        assert_eq!(cx.picture_size("other"), None);
        assert!(!cx.set_picture_sizes(sizes(160)), "the same size");
        assert!(cx.set_picture_sizes(sizes(120)), "a new size of a stream read");
        let mut more = sizes(120);
        more.insert("unread".to_owned(), (1, 1));
        assert!(!cx.set_picture_sizes(more), "only a stream nobody read");
        assert!(cx.set_picture_sizes(BTreeMap::new()), "the stream ended");
        assert_eq!(cx.pictures_read(), ["camera", "other"]);
    }
}
