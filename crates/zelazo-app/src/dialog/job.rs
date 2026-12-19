//! A Windows job object that kills its processes when the last handle to it closes, which is when the application
//! ends for any reason, so a chooser never outlives the application that opened it.

use std::{io, mem, os::windows::io::AsRawHandle, process::Child};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    },
};

pub(super) struct KillOnClose(HANDLE);

impl KillOnClose {
    pub(super) fn holding(child: &Child) -> io::Result<Self> {
        // SAFETY: plain Win32 calls on a handle owned here, closed on every path out.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let owned = Self(job);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if set == 0 || AssignProcessToJobObject(job, child.as_raw_handle()) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(owned)
        }
    }
}

impl Drop for KillOnClose {
    fn drop(&mut self) {
        // SAFETY: the handle was made by `CreateJobObjectW` and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}
