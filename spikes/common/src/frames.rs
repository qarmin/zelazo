use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const RING_LEN: usize = 8;

/// A small ring of pre-rendered RGBA8 frames (moving bars, a bouncing box, an index tick strip).
/// Generation cost is paid once up front so that stream sources are ~free and the benchmark measures the toolkit.
pub struct FrameRing {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Arc<[u8]>>,
}

impl FrameRing {
    pub fn generate(width: u32, height: u32) -> Arc<FrameRing> {
        let frames = std::thread::scope(|s| {
            let hs: Vec<_> = (0..RING_LEN).map(|i| s.spawn(move || Arc::<[u8]>::from(render(width, height, i)))).collect();
            hs.into_iter().map(|h| h.join().expect("frame thread")).collect()
        });
        Arc::new(FrameRing { width, height, frames })
    }

    pub fn bytes_per_frame(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

fn render(w: u32, h: u32, i: usize) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut buf = vec![255u8; w * h * 4];
    let bar_w = w / 8;
    let shift = i * bar_w / RING_LEN;
    let (bx, by, bs) = ((i * w / RING_LEN) % (w - h / 4), h / 3, h / 4);
    for y in 0..h {
        let row = &mut buf[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            let bar = ((x + shift) / bar_w) % 8;
            let g = (y * 255 / h) as u8;
            let (mut r, mut gg, mut b) = (if bar & 1 != 0 { 220 } else { 40 }, if bar & 2 != 0 { 220 } else { 40 }, if bar & 4 != 0 { 220 } else { 40 });
            gg = gg / 2 + g / 2;
            if x >= bx && x < bx + bs && y >= by && y < by + bs {
                (r, gg, b) = (255, 255, 255);
            }
            if y > h - 24 && (x / 16) % RING_LEN == i {
                (r, gg, b) = (255, 0, 0);
            }
            row[x * 4..x * 4 + 4].copy_from_slice(&[r, gg, b, 255]);
        }
    }
    buf
}

/// One simulated stream: a thread publishing the latest frame at `fps`. The UI polls `latest()`.
pub struct StreamHandle {
    latest: Arc<Mutex<(u64, Arc<[u8]>)>>,
    produced: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StreamHandle {
    pub fn spawn(ring: Arc<FrameRing>, fps: u32, stream_index: usize) -> Self {
        let latest = Arc::new(Mutex::new((0u64, ring.frames[stream_index % RING_LEN].clone())));
        let produced = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, p, s) = (latest.clone(), produced.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let period = Duration::from_secs_f64(1.0 / fps as f64);
            let start = Instant::now();
            let mut n = 0u64;
            while !s.load(Ordering::Relaxed) {
                n += 1;
                let frame = ring.frames[(n as usize + stream_index) % RING_LEN].clone();
                *l.lock().expect("lock") = (n, frame);
                p.store(n, Ordering::Relaxed);
                let deadline = start + period * n as u32;
                if let Some(d) = deadline.checked_duration_since(Instant::now()) {
                    std::thread::sleep(d);
                }
            }
        });
        Self { latest, produced, stop, thread: Some(thread) }
    }

    /// (sequence number, RGBA8 pixels). A new sequence number means a new frame to present.
    pub fn latest(&self) -> (u64, Arc<[u8]>) {
        let g = self.latest.lock().expect("lock");
        (g.0, g.1.clone())
    }

    pub fn produced(&self) -> u64 {
        self.produced.load(Ordering::Relaxed)
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
