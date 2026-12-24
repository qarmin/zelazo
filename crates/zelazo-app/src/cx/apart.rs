//! A context for a build beside the real one, which leaves no trace of what it read or asked for.

use std::sync::{Arc, Mutex, PoisonError};

use super::{Appearances, ViewCx};

impl ViewCx {
    /// Answers a view as this context does, and keeps for itself what the view reads, asks for and remembers.
    pub(crate) fn apart(&self) -> Self {
        let appearances = {
            let known = self.appearances.lock().unwrap_or_else(PoisonError::into_inner);
            Appearances {
                shown: known.shown.clone(),
                asked: known.asked.clone(),
            }
        };
        Self {
            ends_asked: Arc::default(),
            places_asked: Arc::default(),
            rows_asked: Arc::default(),
            far_starts_asked: Arc::default(),
            laid: self.laid.unread(),
            pictures: self.pictures.unread(),
            measured: Arc::default(),
            asked: Arc::default(),
            pan_read: Arc::default(),
            focus_read: Arc::default(),
            hover_read: Arc::default(),
            pressed_read: Arc::default(),
            hints_asked: Arc::default(),
            carried_read: Arc::default(),
            pointer_read: Arc::default(),
            scroll_read: Arc::default(),
            wake_at: Arc::default(),
            appearances: Arc::new(Mutex::new(appearances)),
            memo: Arc::default(),
            reads: Arc::default(),
            visible: Arc::default(),
            window_read: Arc::default(),
            ..self.clone()
        }
    }
}
