//! SIGINT, SIGTERM and SIGHUP end the loop instead of the process, so the console's mode and the display come back.

use std::sync::atomic::{AtomicBool, Ordering};

static ASKED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    ASKED.store(true, Ordering::Relaxed);
}

pub fn catch() {
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only stores into an atomic, which is async-signal-safe.
        unsafe { libc::signal(signal, on_signal as *const () as libc::sighandler_t) };
    }
}

/// Whether a signal asked the process to stop; the wait it interrupted returned early.
pub fn asked() -> bool {
    ASKED.load(Ordering::Relaxed)
}
