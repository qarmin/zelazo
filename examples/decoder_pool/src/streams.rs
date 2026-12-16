//! The decoder threads: each stream decodes at its frame rate into the window's GPU when the window draws with wgpu
//! (and `--ram` does not say otherwise), else into RAM, and pushes the frame to its source. A stream the window does
//! not show is not decoded: its thread sleeps until the window shows it again, and one shown smaller than its pictures
//! is decoded at the size of its box, as a decoder with a scaler would.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use zelazo_gpu::{WgpuDevice, wgpu};
use zelazo_video::{Pool, Showing, Videos};

use crate::decoder::SyntheticDecoder;

pub fn source(index: usize) -> String {
    format!("stream-{index}")
}

/// What the decoders did and how many buffers and texture sets their pools ever made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoolStats {
    pub frames_in_ram: u64,
    pub frames_on_gpu: u64,
    pub buffers_made: usize,
    pub texture_sets_made: usize,
}

struct Shared {
    stop: AtomicBool,
    in_ram: AtomicU64,
    on_gpu: AtomicU64,
}

/// The running decoders; dropping this stops and joins their threads.
pub struct Streams {
    shared: Arc<Shared>,
    pools: Vec<(Pool<Vec<u8>>, Pool<Vec<wgpu::Texture>>)>,
    threads: Vec<JoinHandle<()>>,
}

impl Streams {
    /// `count` decoders of `size` pictures pushing frames at `fps` while the window shows them; `ram_only` keeps
    /// every frame in RAM even where the window could take textures, `full_size` every picture at `size`.
    pub fn start(
        videos: &Videos,
        count: usize,
        size: (u32, u32),
        fps: f64,
        (ram_only, full_size): (bool, bool),
    ) -> Self {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            in_ram: AtomicU64::new(0),
            on_gpu: AtomicU64::new(0),
        });
        let period = Duration::from_secs_f64(1.0 / fps.max(0.1));
        let decoders: Vec<_> = (0..count).map(|index| SyntheticDecoder::new(index, size)).collect();
        let pools = decoders
            .iter()
            .map(|decoder| (decoder.buffers.clone(), decoder.textures.clone()))
            .collect();
        let threads = decoders
            .into_iter()
            .enumerate()
            .filter_map(|(index, decoder)| {
                let (shared, videos) = (Arc::clone(&shared), videos.clone());
                std::thread::Builder::new()
                    .name(format!("decoder-{index}"))
                    .spawn(move || play(index, decoder, &shared, &videos, (period, ram_only, full_size)))
                    .ok()
            })
            .collect();
        Self { shared, pools, threads }
    }

    pub fn stats(&self) -> PoolStats {
        PoolStats {
            frames_in_ram: self.shared.in_ram.load(Ordering::Relaxed),
            frames_on_gpu: self.shared.on_gpu.load(Ordering::Relaxed),
            buffers_made: self.pools.iter().map(|(buffers, _)| buffers.made()).sum(),
            texture_sets_made: self.pools.iter().map(|(_, textures)| textures.made()).sum(),
        }
    }
}

impl Drop for Streams {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            drop(thread.join());
        }
    }
}

fn play(
    index: usize,
    mut decoder: SyntheticDecoder,
    shared: &Shared,
    videos: &Videos,
    (period, ram_only, full_size): (Duration, bool, bool),
) {
    let own = decoder.size();
    let target = videos.source(&source(index));
    let mut next = Instant::now();
    while !shared.stop.load(Ordering::Relaxed) {
        if !target.showing().wanted() {
            // Woken early by the window showing the stream; the timeout only lets the thread see `stop`.
            target.wait_while_hidden(Duration::from_millis(100));
            next = Instant::now();
            continue;
        }
        if let (false, Showing::Visible { width, height }) = (full_size, target.showing()) {
            decoder.set_size((width.clamp(1, own.0), height.clamp(1, own.1)));
        }
        let device = videos
            .render_device()
            .filter(|_| !ram_only)
            .and_then(|device| device.native::<WgpuDevice>().cloned());
        let (decoded, counter) = match &device {
            Some(device) => (decoder.decode_on(device), &shared.on_gpu),
            None => (decoder.decode(), &shared.in_ram),
        };
        if let Ok(frame) = decoded {
            target.push(frame);
            counter.fetch_add(1, Ordering::Relaxed);
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}
