//! The virtual terminal in graphics mode while the application draws, so the kernel's console (fbcon) neither
//! draws its text and cursor over the frame nor redraws itself when it thinks the screen changed.

use std::{
    fs::{File, OpenOptions},
    os::fd::AsRawFd,
};

/// The terminal the process runs on, or the active one when it has none (started from ssh or a service).
const TERMINALS: [&str; 2] = ["/dev/tty", "/dev/tty0"];
const KDSETMODE: libc::Ioctl = 0x4B3A;
const KDGETMODE: libc::Ioctl = 0x4B3B;
const KD_GRAPHICS: libc::c_ulong = 1;

pub struct GraphicsMode {
    terminal: File,
    previous: libc::c_ulong,
}

impl GraphicsMode {
    /// `None` (logged) when no terminal takes the mode: the frame may then be drawn over by the console.
    pub fn enter() -> Option<Self> {
        for path in TERMINALS {
            let Ok(terminal) = OpenOptions::new().read(true).write(true).open(path) else {
                continue;
            };
            let mut mode: libc::c_int = 0;
            // SAFETY: KDGETMODE writes one int into `mode`, which lives for the call.
            if unsafe { libc::ioctl(terminal.as_raw_fd(), KDGETMODE, &raw mut mode) } < 0 {
                continue;
            }
            // SAFETY: KDSETMODE takes the mode by value.
            if unsafe { libc::ioctl(terminal.as_raw_fd(), KDSETMODE, KD_GRAPHICS) } < 0 {
                log::warn!("{path}: graphics mode refused: {}", std::io::Error::last_os_error());
                continue;
            }
            return Some(Self {
                terminal,
                previous: libc::c_ulong::try_from(mode).unwrap_or(0),
            });
        }
        log::warn!("no virtual terminal for graphics mode: the console may draw over the application");
        None
    }
}

impl Drop for GraphicsMode {
    fn drop(&mut self) {
        // SAFETY: KDSETMODE takes the mode by value.
        if unsafe { libc::ioctl(self.terminal.as_raw_fd(), KDSETMODE, self.previous) } < 0 {
            log::warn!(
                "could not give the console its mode back: {}",
                std::io::Error::last_os_error()
            );
        }
    }
}
