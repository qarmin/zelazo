//! `caffeinate`, a program of the system: it holds the power assertion and ends with this process by itself (`-w`).

use std::process::{Child, Command, Stdio};

use super::{Held, Hold};

struct Caffeinate(Child);

impl Hold for Caffeinate {}

impl Drop for Caffeinate {
    fn drop(&mut self) {
        if let Err(error) = self.0.kill().and_then(|()| self.0.wait()) {
            log::warn!("caffeinate does not end: {error}");
        }
    }
}

pub(super) fn hold() -> Result<Option<Held>, String> {
    let child = Command::new("caffeinate")
        .args(["-d", "-i", "-w", &std::process::id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("caffeinate: {error}"))?;
    Ok(Some(Box::new(Caffeinate(child))))
}
