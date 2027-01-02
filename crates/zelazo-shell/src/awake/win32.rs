use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

use super::{Held, Hold};

/// The state belongs to the thread of the event loop, which makes and drops this.
struct ThreadState;

impl Hold for ThreadState {}

impl Drop for ThreadState {
    fn drop(&mut self) {
        // SAFETY: a plain call without pointers.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

pub(super) fn hold() -> Result<Option<Held>, String> {
    // SAFETY: a plain call without pointers.
    let before = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
    if before == 0 {
        return Err("SetThreadExecutionState failed".to_owned());
    }
    Ok(Some(Box::new(ThreadState)))
}
