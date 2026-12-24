//! A large value in a message that the message log does not keep.

use std::{
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

/// Carries a value in a message to the one `update` that takes it out. The log of messages holds a clone of every
/// message (a test, the explorer, a window with a control socket), and clones of a parcel share the value, so once it is
/// taken nothing keeps a decoded picture or a listing in memory. A replayed log finds the parcel empty.
pub struct Parcel<T>(Arc<Mutex<Option<T>>>);

impl<T> Parcel<T> {
    pub fn new(value: T) -> Self {
        Self(Arc::new(Mutex::new(Some(value))))
    }

    /// The value, for the first to ask.
    pub fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl<T> Clone for Parcel<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

/// Whether the value is still inside, and not the value: the log prints every message.
impl<T> fmt::Debug for Parcel<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let full = self.0.lock().unwrap_or_else(PoisonError::into_inner).is_some();
        f.write_str(if full { "Parcel(full)" } else { "Parcel(taken)" })
    }
}

/// The same parcel, not an equal value.
impl<T> PartialEq for Parcel<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_to_ask_gets_the_value_and_no_clone_keeps_it() {
        let value = Arc::new(5);
        let parcel = Parcel::new(Arc::clone(&value));
        let logged = parcel.clone();
        assert_eq!(format!("{logged:?}"), "Parcel(full)");
        assert_eq!(parcel.take().as_deref(), Some(&5));
        assert_eq!(logged.take(), None);
        assert_eq!(Arc::strong_count(&value), 1);
        assert_eq!(format!("{logged:?}"), "Parcel(taken)");
        assert_eq!(parcel, logged);
    }
}
