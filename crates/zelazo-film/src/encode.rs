//! Pictures into an MP4 file through `ffmpeg` (H.264, yuv420p, so every player and browser opens it).

use std::{
    io::{Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
};

use crate::FilmError;

pub(crate) const FFMPEG: &str = "ffmpeg";
/// Visually lossless for flat UI pictures and still small; 23 (x264's default) smears thin lines.
const QUALITY_CRF: &str = "18";

pub(crate) struct Encoder {
    child: Child,
    input: Option<ChildStdin>,
}

impl Encoder {
    pub fn start(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, FilmError> {
        let mut child = Command::new(FFMPEG)
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
            .arg(format!("{width}x{height}"))
            .arg("-r")
            .arg(fps.to_string())
            .args(["-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", QUALITY_CRF])
            .args(["-movflags", "+faststart"])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| FilmError::Encoder(format!("cannot start {FFMPEG}: {error}")))?;
        let input = child.stdin.take();
        Ok(Self { child, input })
    }

    pub fn push(&mut self, rgba: &[u8]) -> Result<(), FilmError> {
        let Some(input) = self.input.as_mut() else {
            return Err(FilmError::Encoder("the input is closed".to_owned()));
        };
        if input.write_all(rgba).is_err() {
            return Err(FilmError::Encoder(self.failure()));
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), FilmError> {
        drop(self.input.take());
        let status = self.child.wait()?;
        if status.success() {
            return Ok(());
        }
        Err(FilmError::Encoder(self.failure()))
    }

    fn failure(&mut self) -> String {
        drop(self.input.take());
        drop(self.child.wait());
        let mut said = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            drop(stderr.read_to_string(&mut said));
        }
        format!("it stopped: {}", said.trim())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        drop(self.input.take());
        drop(self.child.wait());
    }
}
