use tiny_skia::{Pixmap, PixmapRef};
use zelazo_layout::Rect;

use crate::nearest::place_picked;
use crate::renderer::Surface;

/// Which pixels along an edge of a picture are drawn.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Edges {
    /// Those whose centres are inside, as a GPU rasterizes the quad.
    Centres,
    /// As tiny-skia fills a path without anti-aliasing: the edge in 64ths of a pixel, rounded half up.
    Rounded,
}

impl Edges {
    fn first_pixel_from(self, edge: f32) -> u32 {
        match self {
            Self::Centres => (edge - 0.5).ceil().max(0.0) as u32,
            Self::Rounded => ((((edge * 64.0) as i32) + 32) >> 6).max(0) as u32,
        }
    }
}

/// `pixmap` stretched over `placed` and cut to `shown`, every pixel the pixels of tiny-skia's bilinear pattern, with
/// the texels and weights of each column and row worked out once rather than for every pixel: a grid of scaled
/// camera frames spent most of its repaint in tiny-skia's sampler.
pub(crate) fn fill_bilinear(
    surface: &mut Surface<'_>,
    (shown, placed, edges): (Rect, [f32; 4], Edges),
    pixmap: PixmapRef<'_>,
    opaque: bool,
) {
    let pixel = |edge: f32| edges.first_pixel_from(edge);
    let left = pixel(shown.x);
    let top = pixel(shown.y);
    let right = pixel(shown.right()).min(surface.pixmap.width());
    let bottom = pixel(shown.bottom()).min(surface.pixmap.height());
    if left >= right || top >= bottom {
        return;
    }
    let [x, y, width, height] = placed;
    let columns: Vec<Taps> = (left..right)
        .map(|column| Taps::along(column, x, width, pixmap.width()))
        .collect();
    let texels = pixmap.data().as_chunks::<4>().0;
    let row_length = pixmap.width() as usize;
    let sample_row = |row: u32, out: &mut [[u8; 4]]| {
        let taps = Taps::along(row, y, height, pixmap.height());
        let rows = || texels.chunks_exact(row_length);
        let (Some(upper), Some(lower)) = (rows().nth(taps.first), rows().nth(taps.second)) else {
            return;
        };
        for (pixel, column) in out.iter_mut().zip(&columns) {
            let corners = (upper.get(column.first), upper.get(column.second));
            let (Some(&above_left), Some(&above_right)) = corners else {
                continue;
            };
            let corners = (lower.get(column.first), lower.get(column.second));
            let (Some(&below_left), Some(&below_right)) = corners else {
                continue;
            };
            *pixel = blend(
                [above_left, above_right, below_left, below_right],
                column.weights,
                taps.weights,
            );
        }
    };
    if opaque && surface.clip.mask_for(shown).is_none() {
        let target_width = surface.pixmap.width() as usize;
        let target = surface.pixmap.data_mut().as_chunks_mut::<4>().0;
        for row in top..bottom {
            let start = row as usize * target_width;
            if let Some(out) = target.get_mut(start + left as usize..start + right as usize) {
                sample_row(row, out);
            }
        }
        return;
    }
    let Some(mut picked) = Pixmap::new(right - left, bottom - top) else {
        return;
    };
    let rows = picked.data_mut().as_chunks_mut::<4>().0.chunks_exact_mut(columns.len());
    for (row, out) in (top..bottom).zip(rows) {
        sample_row(row, out);
    }
    place_picked(surface, shown, (left, top), &picked, opaque);
}

/// The two texels a pixel centre falls between along one axis and their weights.
#[derive(Clone, Copy)]
struct Taps {
    first: usize,
    second: usize,
    weights: [f32; 2],
}

impl Taps {
    /// In tiny-skia's arithmetic, step by step: its inverse of the pattern's scale, the centre mapped by a multiply
    /// and an add, the texels at half a texel either side clamped to the image.
    fn along(pixel: u32, origin: f32, size: f32, texels: u32) -> Self {
        let scale = 1.0 / (size / texels as f32);
        let offset = -origin * scale;
        let centre = (pixel as f32 + 0.5) * scale + offset;
        let shifted = centre + 0.5;
        let fraction = shifted - shifted.floor();
        let last = f32::from_bits((texels as f32).to_bits() - 1);
        let index = |at: f32| at.max(0.0).min(last) as usize;
        let first = centre + -0.5;
        Self {
            first: index(first),
            second: index(first + 1.0),
            weights: [1.0 - fraction, fraction],
        }
    }
}

/// The texels above left, above right, below left and below right, summed in tiny-skia's order and rounded as it
/// stores.
fn blend(texels: [[u8; 4]; 4], across: [f32; 2], down: [f32; 2]) -> [u8; 4] {
    const FACTOR: f32 = 1.0 / 255.0;
    let weights = [
        across[0] * down[0],
        across[1] * down[0],
        across[0] * down[1],
        across[1] * down[1],
    ];
    let mut sum = [0.0_f32; 4];
    for (texel, weight) in texels.into_iter().zip(weights) {
        for (total, channel) in sum.iter_mut().zip(texel) {
            *total += weight * (f32::from(channel) * FACTOR);
        }
    }
    store(sum)
}

/// Rounded half to even as tiny-skia's conversion does, with no clamp to 0..1, as weights summing to one keep the sum
/// within a rounding of it.
#[cfg(target_arch = "x86_64")]
fn store([red, green, blue, alpha]: [f32; 4]) -> [u8; 4] {
    use std::arch::x86_64::{
        _mm_cvtps_epi32, _mm_cvtsi128_si32, _mm_mul_ps, _mm_packs_epi32, _mm_packus_epi16, _mm_set_ps, _mm_set1_ps,
    };
    // The packed conversion rounds in the default rounding mode, half to even; four scalar saturating casts were a
    // third of the sampler's time.
    // SAFETY: SSE2 is part of every x86_64 target.
    let packed = unsafe {
        let whole = _mm_cvtps_epi32(_mm_mul_ps(_mm_set_ps(alpha, blue, green, red), _mm_set1_ps(255.0)));
        let words = _mm_packs_epi32(whole, whole);
        _mm_cvtsi128_si32(_mm_packus_epi16(words, words))
    };
    packed.to_le_bytes()
}

/// Rounded half to even as tiny-skia's conversion does: adding and taking away 2^23 does it without a call to `rintf`.
#[cfg(not(target_arch = "x86_64"))]
fn store(sum: [f32; 4]) -> [u8; 4] {
    const ROUND: f32 = 8_388_608.0;
    sum.map(|value| ((value * 255.0 + ROUND) - ROUND) as u8)
}

#[cfg(test)]
#[path = "bilinear_tests.rs"]
mod tests;
