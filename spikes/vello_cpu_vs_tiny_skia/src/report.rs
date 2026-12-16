use std::{
    fs::File,
    io::BufWriter,
    path::Path,
    time::{Duration, Instant},
};

use crate::{
    prim::{Backend, Prim},
    shapes::{HEIGHT, WIDTH},
};

pub struct Timing {
    pub min_ms: f64,
    pub median_ms: f64,
}

const WARMUP: usize = 2;
const MIN_RUNS: usize = 7;
const MAX_RUNS: usize = 60;

pub fn bench(backend: &mut dyn Backend, prim: Prim, budget: Duration) -> Timing {
    backend.prepare(prim);
    for _ in 0..WARMUP {
        backend.draw(prim);
    }
    let start = Instant::now();
    let mut samples = Vec::new();
    while samples.len() < MIN_RUNS || (start.elapsed() < budget && samples.len() < MAX_RUNS) {
        let t = Instant::now();
        backend.draw(prim);
        samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(f64::total_cmp);
    Timing {
        min_ms: samples[0],
        median_ms: samples[samples.len() / 2],
    }
}

pub struct Diff {
    pub max: u8,
    pub mean: f64,
    pub over_two: usize,
}

pub fn diff(a: &[u8], b: &[u8]) -> Diff {
    let mut max = 0;
    let mut sum = 0u64;
    let mut over_two = 0;
    for (pa, pb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0.iter()) {
        let worst = pa.iter().zip(pb).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
        max = max.max(worst);
        over_two += usize::from(worst > 2);
        sum += pa.iter().zip(pb).map(|(x, y)| u64::from(x.abs_diff(*y))).sum::<u64>();
    }
    Diff {
        max,
        mean: sum as f64 / a.len() as f64,
        over_two,
    }
}

pub fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn write_png(path: &Path, rgba: &[u8]) {
    let file = BufWriter::new(File::create(path).expect("png file"));
    let mut encoder = png::Encoder::new(file, u32::from(WIDTH), u32::from(HEIGHT));
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("png header")
        .write_image_data(rgba)
        .expect("png data");
}

pub fn diff_image(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .flat_map(|(pa, pb)| {
            let worst = pa.iter().zip(pb).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
            let v = 255 - worst.saturating_mul(16);
            [255, v, v, 255]
        })
        .collect()
}
