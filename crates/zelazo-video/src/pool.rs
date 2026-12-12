//! What a decoder recycles: a buffer or a set of textures goes back to its pool when the last frame showing it is
//! dropped, by the window or by the stream that got a newer frame. A `Pooled<Vec<u8>>` is a `FrameBuffer`, so a
//! decoder that fills pooled buffers allocates nothing per frame once its pool holds as many as are in flight.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

struct Shared<T> {
    free: Mutex<Vec<T>>,
    made: AtomicUsize,
    taken: AtomicUsize,
}

/// Free items shared by every clone; `T` is anything a decoder reuses (byte buffers, texture sets).
pub struct Pool<T> {
    shared: Arc<Shared<T>>,
}

impl<T> Clone for Pool<T> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared {
                free: Mutex::new(Vec::new()),
                made: AtomicUsize::new(0),
                taken: AtomicUsize::new(0),
            }),
        }
    }
}

impl<T> Pool<T> {
    /// A free item that `fits`, else a new one from `make`; free items that do not fit are dropped.
    pub fn take(&self, fits: impl Fn(&T) -> bool, make: impl FnOnce() -> T) -> Pooled<T> {
        self.shared.taken.fetch_add(1, Ordering::Relaxed);
        let reused = {
            let mut free = self.shared.free.lock().unwrap_or_else(PoisonError::into_inner);
            free.retain(&fits);
            free.pop()
        };
        let item = reused.unwrap_or_else(|| {
            self.shared.made.fetch_add(1, Ordering::Relaxed);
            make()
        });
        Pooled {
            item: Some(item),
            pool: self.clone(),
        }
    }

    /// Items ever made; far fewer than `taken` while frames come back.
    pub fn made(&self) -> usize {
        self.shared.made.load(Ordering::Relaxed)
    }

    pub fn taken(&self) -> usize {
        self.shared.taken.load(Ordering::Relaxed)
    }

    /// Items back in the pool, waiting to be taken again.
    pub fn free(&self) -> usize {
        self.shared.free.lock().unwrap_or_else(PoisonError::into_inner).len()
    }
}

/// An item out of its pool until it is dropped.
pub struct Pooled<T> {
    item: Option<T>,
    pool: Pool<T>,
}

/// `None` only while the item goes back in `drop`.
impl<T> Pooled<T> {
    pub fn get(&self) -> Option<&T> {
        self.item.as_ref()
    }

    /// The item, to fill before it is shared.
    pub fn get_mut(&mut self) -> Option<&mut T> {
        self.item.as_mut()
    }
}

impl AsRef<[u8]> for Pooled<Vec<u8>> {
    fn as_ref(&self) -> &[u8] {
        self.item.as_deref().unwrap_or_default()
    }
}

impl<T> Drop for Pooled<T> {
    fn drop(&mut self) {
        if let Some(item) = self.item.take() {
            self.pool
                .shared
                .free
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(item);
        }
    }
}
