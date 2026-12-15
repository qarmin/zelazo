use crate::{
    prim::{Backend, Prim, RADIUS},
    shapes::{HEIGHT, Rect, WIDTH, cells, color},
};

const SUBSAMPLES: u32 = 16;

fn inside(rect: Rect, radius: f32, x: f32, y: f32) -> bool {
    if x < rect.x || x > rect.x + rect.w || y < rect.y || y > rect.y + rect.h {
        return false;
    }
    let cx = x.clamp(rect.x + radius, rect.x + rect.w - radius);
    let cy = y.clamp(rect.y + radius, rect.y + rect.h - radius);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

fn coverage(rect: Rect, px: u16, py: u16) -> f32 {
    let mut hits = 0;
    for sy in 0..SUBSAMPLES {
        for sx in 0..SUBSAMPLES {
            let x = f32::from(px) + (sx as f32 + 0.5) / SUBSAMPLES as f32;
            let y = f32::from(py) + (sy as f32 + 0.5) / SUBSAMPLES as f32;
            hits += u32::from(inside(rect, RADIUS, x, y));
        }
    }
    hits as f32 / (SUBSAMPLES * SUBSAMPLES) as f32
}

/// Expected frame of `Prim::RrectFill` computed from analytic coverage (cells do not overlap).
pub fn rrect_reference() -> Vec<u8> {
    let mut frame = vec![255u8; usize::from(WIDTH) * usize::from(HEIGHT) * 4];
    for (i, cell) in cells().iter().enumerate() {
        let [r, g, b, a] = color(i, 200);
        let (x0, y0) = (cell.x.floor() as u16, cell.y.floor() as u16);
        let (x1, y1) = ((cell.x + cell.w).ceil() as u16, (cell.y + cell.h).ceil() as u16);
        for y in y0..y1 {
            for x in x0..x1 {
                let alpha = coverage(*cell, x, y) * f32::from(a) / 255.0;
                let at = (usize::from(y) * usize::from(WIDTH) + usize::from(x)) * 4;
                for (k, c) in [r, g, b].into_iter().enumerate() {
                    frame[at + k] = (f32::from(c) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
                }
            }
        }
    }
    frame
}

pub fn run(backends: &mut [&mut dyn Backend]) {
    let reference = rrect_reference();
    println!("| backend | max abs error | mean abs error (x1000) | px error > 2 | px error > 8 |");
    println!("|---|---|---|---|---|");
    for backend in backends {
        backend.draw(Prim::RrectFill);
        let frame = backend.pixels();
        let mut max = 0u8;
        let mut sum = 0u64;
        let (mut over2, mut over8) = (0, 0);
        for (p, q) in frame.as_chunks::<4>().0.iter().zip(reference.as_chunks::<4>().0.iter()) {
            let worst = p[..3]
                .iter()
                .zip(&q[..3])
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0);
            max = max.max(worst);
            sum += p[..3]
                .iter()
                .zip(&q[..3])
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum::<u64>();
            over2 += usize::from(worst > 2);
            over8 += usize::from(worst > 8);
        }
        let mean = sum as f64 / (frame.len() / 4 * 3) as f64;
        println!(
            "| {} | {max} | {:.1} | {over2} | {over8} |",
            backend.name(),
            mean * 1000.0
        );
    }
}
