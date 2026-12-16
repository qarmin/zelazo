//! Simulated MJPEG cameras: a few JPEG frames are encoded once, then every camera thread decodes them in a loop at
//! its frame rate and publishes the result, which is exactly the work a real USB or IP camera feed costs.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use zelazo_video::{FrameSource, Orientation, ProducerReport, Showing, Videos};

use crate::decoder::{MjpegDecoder, MjpegOutput};

#[derive(Debug, thiserror::Error)]
pub enum CameraError {
    #[error("encoding a frame failed: {0}")]
    Encode(String),
    #[error("a thread encoding frames panicked")]
    Panicked,
}

/// Frames in the loop every camera plays; each camera starts at another one.
pub const LOOP_FRAMES: usize = 12;

pub fn source(index: usize) -> String {
    format!("camera-{index}")
}

/// One picture of the loop: diagonal bands that move with `frame` and a block that walks across, so motion,
/// tearing and a stuck stream are all visible.
pub fn picture(width: u32, height: u32, frame: usize) -> Vec<u8> {
    let shift = (frame as u32) * width / (LOOP_FRAMES as u32 * 4);
    let block = (
        frame as u32 * width / LOOP_FRAMES as u32,
        height / 3,
        width / 10,
        height / 3,
    );
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            let inside = x >= block.0 && x < block.0 + block.2 && y >= block.1 && y < block.1 + block.3;
            let band = ((x + y + shift) / (width / 16).max(1)) % 2;
            let pixel = if inside {
                [250, 250, 250]
            } else if band == 0 {
                [(x * 200 / width) as u8 + 30, 60, (y * 200 / height) as u8 + 30]
            } else {
                [20, (x * 160 / width) as u8 + 40, 90]
            };
            rgb.extend_from_slice(&pixel);
        }
    }
    rgb
}

/// The frame as a camera sends it: 4:2:2 like most USB cameras.
pub fn encode(rgb: &[u8], width: u32, height: u32) -> Result<Vec<u8>, CameraError> {
    imagia::Image::from_u8(width, height, imagia::ColorType::Rgb, rgb.to_vec())
        .and_then(|image| {
            image.encode(imagia::Encode::Jpeg {
                quality: 85,
                subsampling: imagia::Subsampling::S422,
            })
        })
        .map_err(|error| CameraError::Encode(error.to_string()))
}

/// The loop of frames every camera plays, encoded on as many threads as there are frames.
pub fn encode_loop(width: u32, height: u32) -> Result<Arc<Vec<Vec<u8>>>, CameraError> {
    let frames: Vec<_> = std::thread::scope(|scope| {
        #[expect(
            clippy::needless_collect,
            reason = "every job must be spawned before the first is joined"
        )]
        let jobs: Vec<_> = (0..LOOP_FRAMES)
            .map(|frame| scope.spawn(move || encode(&picture(width, height, frame), width, height)))
            .collect();
        jobs.into_iter()
            .map(|job| job.join().unwrap_or(Err(CameraError::Panicked)))
            .collect()
    });
    Ok(Arc::new(frames.into_iter().collect::<Result<_, _>>()?))
}

/// What the cameras did, for the status line and the protocol.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DecodeStats {
    pub frames: u64,
    pub failures: u64,
    /// Camera frames dropped without decoding because the window had not taken the last one yet.
    pub skipped_unseen: u64,
    pub decode_ms_total: f64,
}

struct Shared {
    stop: AtomicBool,
    stats: Mutex<DecodeStats>,
}

/// How every camera sends: frames a second, what its decoder gives, and how its picture is turned (a camera mounted on
/// its side, a front camera's mirror image), which the renderers apply without a copy.
#[derive(Clone, Copy, Debug)]
pub struct Feed {
    pub fps: f64,
    pub output: MjpegOutput,
    pub orientation: Orientation,
    /// Decode every camera frame, also those that would replace a frame the window has not taken yet.
    pub decode_all: bool,
    /// Decode whole frames, also for a tile a fraction of their size would cover.
    pub full_frames: bool,
}

/// The running cameras; dropping this stops and joins their threads.
pub struct Cameras {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Cameras {
    /// `count` camera threads publishing frames at `fps` while the window shows them (`FrameSource::showing`).
    pub fn start(videos: &Videos, frames: &Arc<Vec<Vec<u8>>>, count: usize, feed: Feed) -> Self {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            stats: Mutex::new(DecodeStats::default()),
        });
        let period = Duration::from_secs_f64(1.0 / feed.fps.max(0.1));
        let threads = (0..count)
            .map(|index| {
                let (shared, frames, target) = (Arc::clone(&shared), Arc::clone(frames), videos.source(&source(index)));
                std::thread::Builder::new()
                    .name(format!("zelazo-{}", source(index)))
                    .spawn(move || play(index, &shared, &frames, &target, (period, feed)))
            })
            .filter_map(Result::ok)
            .collect();
        Self { shared, threads }
    }

    pub fn stats(&self) -> DecodeStats {
        *self.shared.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Cameras {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            drop(thread.join());
        }
    }
}

fn play(index: usize, shared: &Shared, frames: &[Vec<u8>], target: &FrameSource, (period, feed): (Duration, Feed)) {
    let mut decoder = MjpegDecoder::with_output(feed.output);
    let mut report = ProducerReport {
        name: "camera_wall MJPEG".to_owned(),
        ..ProducerReport::default()
    };
    let mut next = Instant::now();
    let mut frame = index * 5;
    while !shared.stop.load(Ordering::Relaxed) {
        if !target.showing().wanted() {
            // Woken early by the window showing the camera; the timeout only lets the thread see `stop`.
            target.wait_while_hidden(Duration::from_millis(100));
            next = Instant::now();
            continue;
        }
        report.received += 1;
        if !feed.decode_all && target.unseen() {
            // Every JPEG stands alone, so one the window could not show yet is dropped instead of decoded.
            report.skipped += 1;
            shared
                .stats
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .skipped_unseen += 1;
        } else if let Some(jpeg) = frames.get(frame % frames.len().max(1)) {
            if let (false, Showing::Visible { width, height }) = (feed.full_frames, target.showing()) {
                // The box is the shown picture's; a quarter turn makes the decoded one the other way round.
                decoder.set_at_least(Some(feed.orientation.displayed((width, height))));
            }
            let started = Instant::now();
            let decoded = decoder.decode(jpeg);
            let elapsed = started.elapsed();
            let spent = elapsed.as_secs_f64() * 1000.0;
            let failed = decoded.is_err();
            match decoded {
                Ok(decoded) => {
                    report.made += 1;
                    report.frame_time = (report.frame_time * 7 + elapsed) / 8;
                    target.push(decoded.with_orientation(feed.orientation));
                }
                Err(error) => {
                    report.failed += 1;
                    report.last_error = Some(error.to_string());
                }
            }
            let mut stats = shared.stats.lock().unwrap_or_else(PoisonError::into_inner);
            stats.frames += 1;
            stats.failures += u64::from(failed);
            stats.decode_ms_total += spent;
        }
        target.report(report.clone());
        frame += 1;
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}
