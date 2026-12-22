//! Memory the application freed goes back to the system once the window is idle. glibc keeps what a thread frees in
//! the arena of the thread that allocated it, and an arena gives pages back only from its top: a listing built on a
//! task thread and dropped on the window's thread stayed resident, so a file manager refreshing a folder of 100k
//! files grew by about 30 MB with each refresh (one arena per core, up to eight per core).

use web_time::Instant;

/// Trims at most once per application update: an idle window that wakes for a timer or a blink has freed nothing.
#[derive(Debug, Default)]
pub(super) struct IdleTrim {
    trimmed_at: Option<u64>,
}

impl IdleTrim {
    /// The window is about to sleep until the next event; `updates` is `Runtime::updates`.
    pub(super) fn idle(&mut self, updates: u64) {
        if self.trimmed_at == Some(updates) {
            return;
        }
        self.trimmed_at = Some(updates);
        let start = Instant::now();
        if trim() {
            log::debug!("freed memory given back to the system in {:?}", start.elapsed());
        }
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn trim() -> bool {
    // SAFETY: malloc_trim takes no pointers and is safe to call from any thread at any time.
    unsafe { libc::malloc_trim(0) == 1 }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn trim() -> bool {
    false
}
