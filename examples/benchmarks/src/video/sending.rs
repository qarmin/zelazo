//! The threads that send the frames while a video scenario is on screen: only a window driven by the benchmark has
//! them.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use zelazo_video::{PixelFormat, PlaneLayout, VideoFrame, Videos};

use super::{Mode, RING};
use crate::scenes::{STREAMS, video_source};

impl Mode {
    fn period(self) -> Duration {
        Duration::from_nanos(1_000_000_000 / u64::from(self.fps()))
    }
}

/// What the senders send, if anything: only a video scenario has streams on screen, and a frame nobody shows would
/// still wake the window and take the CPU of every other scenario.
/// The senders wait on the condition while off, so a still screen is not woken by them.
static SENDING: (Mutex<Option<Mode>>, Condvar) = (Mutex::new(None), Condvar::new());

pub fn send_frames(mode: Option<Mode>) {
    *SENDING.0.lock().unwrap_or_else(PoisonError::into_inner) = mode;
    SENDING.1.notify_all();
}

fn wait_until_sending() -> Mode {
    let mut sending = SENDING.0.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if let Some(mode) = *sending {
            return mode;
        }
        sending = SENDING.1.wait(sending).unwrap_or_else(PoisonError::into_inner);
    }
}

/// When `stream` sends next: every period on a clock all streams share, each a part of a period after the one
/// before it, as cameras that know nothing of each other. A frame is due by the clock however long the one before
/// it took to make, so a stream sends as many frames a second as it is said to.
fn next_due(started: Instant, stream: usize, period: Duration) -> Instant {
    let shift = period.mul_f64(stream as f64 / STREAMS as f64);
    let periods = started.elapsed().saturating_sub(shift).as_nanos() / period.as_nanos() + 1;
    started + shift + period.mul_f64(periods as f64)
}

/// Starts one sending thread per stream; they run as long as the process but send only while `send_frames` names a
/// mode.
pub fn start(videos: &Videos) {
    let started = Instant::now();
    for stream in 0..STREAMS {
        let source = videos.source(&video_source(stream));
        thread::spawn(move || {
            for step in (0..RING).cycle() {
                let mode = wait_until_sending();
                let frames = mode.ring();
                thread::sleep(next_due(started, stream, mode.period()).saturating_duration_since(Instant::now()));
                let layout = [PlaneLayout {
                    offset: 0,
                    stride: mode.width() as usize * 4,
                }];
                let size = (mode.width(), mode.height());
                if let Some(data) = frames.get((step + stream) % RING)
                    && let Ok(frame) = VideoFrame::from_planes(PixelFormat::Rgba8, size, Arc::clone(data) as _, &layout)
                {
                    source.push(frame);
                }
            }
        });
    }
}
