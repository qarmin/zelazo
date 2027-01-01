//! Messages from threads the application owns: a service runtime, a socket, a hardware watcher.

use std::{
    collections::VecDeque,
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    executor::Waker,
    task::{Answer, Ticket, is_cancelled},
};

/// Where a thread of the application's own puts messages for its `update`. A task ends in one message; this is for
/// what has no end: every new state a service publishes, every event of a bus. `send` never blocks, and wakes the
/// window when there is one; a test delivers what was sent by pumping the runtime. Clones send to the same runtime.
pub struct Inbox<Msg> {
    shared: Arc<Shared<Msg>>,
}

struct Shared<Msg> {
    waiting: Mutex<VecDeque<Answer<Msg>>>,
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
        self.put(Answer::new(msg, None));
    }

    fn put(&self, answer: Answer<Msg>) {
        self.shared
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(answer);
        self.wake();
    }

    /// Wakes the window, when there is one, to pump its runtime.
    pub fn wake(&self) {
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

    pub(crate) fn take(&self) -> VecDeque<Answer<Msg>> {
        std::mem::take(&mut *self.shared.waiting.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The sending end of an [`Inbox`] that can be handed to work whose messages are of another type than the inbox's:
/// what `Task::stream` gives its closure.
pub struct Sender<Msg> {
    send: Arc<dyn Fn(Msg) + Send + Sync>,
    ticket: Option<Ticket>,
}

impl<Msg> Clone for Sender<Msg> {
    fn clone(&self) -> Self {
        Self {
            send: Arc::clone(&self.send),
            ticket: self.ticket.clone(),
        }
    }
}

impl<Msg> fmt::Debug for Sender<Msg> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sender")
    }
}

impl<Msg: 'static> Sender<Msg> {
    /// Queues `msg` for the application's `update`; never blocks. Dropped when the task was cancelled.
    pub fn send(&self, msg: Msg) {
        if !self.is_cancelled() {
            (self.send)(msg);
        }
    }

    /// Nobody waits for what the work sends any more: a later update cancelled its task or started another of its
    /// name ([`Task::named`](crate::Task::named)). Long work asks now and then and returns early; its last message
    /// is dropped too, so it may be any.
    pub fn is_cancelled(&self) -> bool {
        is_cancelled(self.ticket.as_ref())
    }

    /// A sender of `Other` messages that turns each into a `Msg` first.
    pub fn map<Other: 'static>(&self, change: impl Fn(Other) -> Msg + Send + Sync + 'static) -> Sender<Other> {
        let inner = Arc::clone(&self.send);
        Sender {
            send: Arc::new(move |msg| inner(change(msg))),
            ticket: self.ticket.clone(),
        }
    }
}

impl<Msg: Send + 'static> Inbox<Msg> {
    /// A sender into this inbox.
    pub fn sender(&self) -> Sender<Msg> {
        self.sender_of(None)
    }

    /// A sender for the work of a named task: what it sent is dropped once the task is cancelled.
    pub(crate) fn sender_of(&self, ticket: Option<Ticket>) -> Sender<Msg> {
        let inbox = self.clone();
        let carried = ticket.clone();
        Sender {
            send: Arc::new(move |msg| inbox.put(Answer::new(msg, carried.clone()))),
            ticket,
        }
    }
}
