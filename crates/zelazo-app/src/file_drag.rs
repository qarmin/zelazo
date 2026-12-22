//! Files dragged out of the window to another application (a file manager, a mail composer, a desktop): what the drag
//! offers and how it ended.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

/// What the place the files are dropped on may do with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DragAction {
    Copy,
    /// The receiver moves the files itself (as a file manager does with a move drop): the source only shows that
    /// they are gone, it deletes nothing.
    Move,
    Link,
}

/// A drag of files out of the window: the files and the actions offered, the preferred one first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDrag {
    pub files: Vec<PathBuf>,
    pub actions: Vec<DragAction>,
}

impl FileDrag {
    /// The action asked for while nothing else is agreed: the first offered one, a copy when none is.
    pub fn preferred(&self) -> DragAction {
        self.actions.first().copied().unwrap_or(DragAction::Copy)
    }
}

/// How a drag of files out of the window ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragOutcome {
    /// Dropped on a window that took the files with this action.
    Dropped(DragAction),
    /// Released over nothing that takes files, refused, or the receiver did not finish.
    Cancelled,
    /// The platform cannot drag out of the window (Wayland through winit, Windows, macOS, the web, a headless run).
    Unsupported,
}

/// Called once when the drag ends; may be called from another thread.
pub type DragFinish = Box<dyn FnOnce(DragOutcome) + Send>;

/// A drag a [`crate::MemoryPlatform`] holds until a test ends it (`Harness::finish_file_drag`).
#[derive(Clone, Default)]
pub(crate) struct PendingDrag(Arc<Mutex<Option<(FileDrag, DragFinish)>>>);

impl PendingDrag {
    pub(crate) fn start(&self, drag: FileDrag, finish: DragFinish) {
        let replaced = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace((drag, finish));
        // A new drag can only start after the press of the old one ended.
        if let Some((_, finish)) = replaced {
            finish(DragOutcome::Cancelled);
        }
    }

    pub(crate) fn take(&self) -> Option<(FileDrag, DragFinish)> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
    }

    fn files(&self) -> Option<FileDrag> {
        let pending = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        pending.as_ref().map(|(drag, _)| drag.clone())
    }
}

impl std::fmt::Debug for PendingDrag {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "PendingDrag({:?})", self.files())
    }
}

impl PartialEq for PendingDrag {
    fn eq(&self, other: &Self) -> bool {
        self.files() == other.files()
    }
}

impl Eq for PendingDrag {}
