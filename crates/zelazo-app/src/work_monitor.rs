//! What the application's own code is at on the thread of the window, for another thread to ask while it runs: a window
//! that waits for a lock or walks an endless loop cannot say so itself.

use std::{
    fmt,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use web_time::Instant;

use crate::log::Source;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// `App::update`, with the effects it asked for that run at once.
    Update { message: String, source: Source },
    /// `App::view`.
    View,
}

impl fmt::Display for Work {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Update { message, source } => write!(out, "`update` for {message} ({source})"),
            Self::View => write!(out, "`view`"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunningWork {
    pub work: Work,
    /// The same call has the same number.
    pub call: u64,
    since: Instant,
}

impl RunningWork {
    pub fn lasts(&self) -> Duration {
        self.since.elapsed()
    }
}

#[derive(Default)]
struct State {
    running: Option<RunningWork>,
    calls: u64,
    /// Somebody sleeps until the next call: waking costs a system call, so it is done only then.
    awaited: bool,
    closed: bool,
}

/// Handed to [`crate::Runtime::monitor_work`] and to the thread that watches.
#[derive(Clone, Default)]
pub struct WorkMonitor(Arc<(Mutex<State>, Condvar)>);

impl WorkMonitor {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What runs now, `None` between the calls.
    pub fn running(&self) -> Option<RunningWork> {
        self.state().running.clone()
    }

    /// Sleeps until a call runs; returns false once the monitor is closed.
    pub fn wait_for_work(&self) -> bool {
        let mut state = self.state();
        while state.running.is_none() && !state.closed {
            state.awaited = true;
            state = self.0.1.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        !state.closed
    }

    /// Ends the thread that waits.
    pub fn close(&self) {
        self.state().closed = true;
        self.0.1.notify_all();
    }

    /// The work runs until the answer is dropped.
    #[must_use = "the work ends when the guard is dropped"]
    pub fn begin(&self, work: Work) -> WorkGuard {
        let mut state = self.state();
        state.calls += 1;
        state.running = Some(RunningWork {
            work,
            call: state.calls,
            since: Instant::now(),
        });
        let awaited = std::mem::take(&mut state.awaited);
        drop(state);
        if awaited {
            self.0.1.notify_all();
        }
        WorkGuard(self.clone())
    }
}

/// The work it was made for runs until it is dropped.
pub struct WorkGuard(WorkMonitor);

impl Drop for WorkGuard {
    fn drop(&mut self) {
        self.0.state().running = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saving() -> Work {
        Work::Update {
            message: "Save".to_owned(),
            source: Source::Timer,
        }
    }

    #[test]
    fn work_is_seen_while_it_runs_and_each_call_has_its_number() {
        let monitor = WorkMonitor::default();
        assert!(monitor.running().is_none());
        let guard = monitor.begin(saving());
        let first = monitor.running().expect("it runs");
        assert_eq!(first.work.to_string(), "`update` for Save (a timer)");
        drop(guard);
        assert!(monitor.running().is_none());
        let _guard = monitor.begin(Work::View);
        assert_ne!(monitor.running().expect("it runs").call, first.call);
    }

    #[test]
    fn a_waiting_thread_wakes_for_work_and_ends_when_closed() {
        let monitor = WorkMonitor::default();
        let waiting = std::thread::spawn({
            let monitor = monitor.clone();
            move || monitor.wait_for_work()
        });
        let guard = monitor.begin(Work::View);
        assert!(waiting.join().expect("no panic"));
        drop(guard);
        let waiting = std::thread::spawn({
            let monitor = monitor.clone();
            move || monitor.wait_for_work()
        });
        monitor.close();
        assert!(!waiting.join().expect("no panic"));
    }
}
