//! Messages from threads the application owns: a service runtime, a socket, a hardware watcher.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::executor::Waker;

/// Where a thread of the application's own puts messages for its `update`. A task ends in one message; this is for
/// what has no end: every new state a service publishes, every event of a bus. `send` never blocks, and wakes the
/// window when there is one; a test delivers what was sent by pumping the runtime. Clones send to the same runtime.
pub struct Inbox<Msg> {
    shared: Arc<Shared<Msg>>,
}

struct Shared<Msg> {
    waiting: Mutex<VecDeque<Msg>>,
    waker: Mutex<Option<Waker>>,
}

impl<Msg> Clone for Inbox<Msg> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<Msg> Default for Inbox<Msg> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Msg> fmt::Debug for Inbox<Msg> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Inbox({} waiting)", self.len())
    }
}

impl<Msg> Inbox<Msg> {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                waiting: Mutex::new(VecDeque::new()),
                waker: Mutex::new(None),
            }),
        }
    }

    /// Queues `msg` for the next pump of the runtime that listens, and wakes its window.
    pub fn send(&self, msg: Msg) {
        self.shared
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(msg);
        let waker = self.shared.waker.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(wake) = waker {
            wake();
        }
    }

    /// Messages sent and not delivered yet.
    pub fn len(&self) -> usize {
        self.shared.waiting.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// What a window calls so that `send` wakes its event loop; also wakes it now when messages already wait.
    pub fn set_waker(&self, waker: Waker) {
        let waiting = !self.is_empty();
        if waiting {
            waker();
        }
        *self.shared.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker);
    }

    pub(crate) fn take(&self) -> VecDeque<Msg> {
        std::mem::take(&mut *self.shared.waiting.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The sending end of an [`Inbox`] that can be handed to work whose messages are of another type than the inbox's:
/// what `Task::stream` gives its closure.
pub struct Sender<Msg>(Arc<dyn Fn(Msg) + Send + Sync>);

impl<Msg> Clone for Sender<Msg> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<Msg> fmt::Debug for Sender<Msg> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sender")
    }
}

impl<Msg: 'static> Sender<Msg> {
    /// Queues `msg` for the application's `update`; never blocks.
    pub fn send(&self, msg: Msg) {
        (self.0)(msg);
    }

    /// A sender of `Other` messages that turns each into a `Msg` first.
    pub fn map<Other: 'static>(&self, change: impl Fn(Other) -> Msg + Send + Sync + 'static) -> Sender<Other> {
        let inner = Arc::clone(&self.0);
        Sender(Arc::new(move |msg| inner(change(msg))))
    }
}

impl<Msg: Send + 'static> Inbox<Msg> {
    /// A sender into this inbox.
    pub fn sender(&self) -> Sender<Msg> {
        let inbox = self.clone();
        Sender(Arc::new(move |msg| inbox.send(msg)))
    }
}
