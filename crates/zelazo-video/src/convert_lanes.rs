use super::{ChromaPlanes, Source, chroma_shift};
use crate::format::Coefficients;

/// Converts the rows from `first_row` into `rgba`, as many as it holds; the chroma of a row is read once per chroma
/// row and spread to its pixels, so the pixels of a row convert in plain lanes the optimizer vectorizes.
pub(super) fn rows_in_lanes(source: &Source<'_>, first_row: usize, width: usize, rgba: &mut [u8]) {
    let (across, down) = source.subsampling;
    let mut lanes = PixelShifts::new(width);
    let mut chroma_row = None;
    for (index, out) in rgba.chunks_exact_mut(width * 4).enumerate() {
        let row = first_row + index;
        if chroma_row != Some(row / down) {
            chroma_row = Some(row / down);
            lanes.spread(source, row / down, across);
        }
        lanes.convert(&source.coefficients, source.luma_row(row), out.as_chunks_mut::<4>().0);
    }
}

/// What the chroma adds to red, takes from green and adds to blue, for every pixel of a row, and for every chroma
/// sample of it before it is spread.
struct PixelShifts {
    red: Vec<f32>,
    green: Vec<f32>,
    blue: Vec<f32>,
    samples: [Vec<f32>; 3],
}

impl PixelShifts {
    fn new(width: usize) -> Self {
        Self {
            red: vec![0.0; width],
            green: vec![0.0; width],
            blue: vec![0.0; width],
            samples: [const { Vec::new() }; 3],
        }
    }

    /// The shifts of chroma row `row`; a plane row short of the frame's width leaves the rest neutral.
    fn spread(&mut self, source: &Source<'_>, row: usize, across: usize) {
        let c = &source.coefficients;
        let count = match &source.chroma {
            ChromaPlanes::Neutral => 0,
            ChromaPlanes::Interleaved(uv) => self.shift_samples(c, uv.row(row).as_chunks::<2>().0.iter().copied()),
            ChromaPlanes::Planar(u, v) => {
                self.shift_samples(c, u.row(row).iter().zip(v.row(row)).map(|(&u, &v)| [u, v]))
            }
        };
        let spread = self.spread_samples(across, count);
        if count < source.chroma_width {
            let [red, green, blue] = chroma_shift(c, 128, 128);
            let rest = self
                .red
                .iter_mut()
                .zip(&mut self.green)
                .zip(&mut self.blue)
                .skip(spread * across);
            for ((r, g), b) in rest {
                *r = red;
                *g = green;
                *b = blue;
            }
        }
    }

    /// The shifts of each of `samples` in a loop of its own, which the optimizer vectorizes; returns how many.
    fn shift_samples(&mut self, c: &Coefficients, samples: impl ExactSizeIterator<Item = [u8; 2]>) -> usize {
        let count = samples.len();
        for shifts in &mut self.samples {
            shifts.resize(count, 0.0);
        }
        let [red, green, blue] = &mut self.samples;
        for (((red, green), blue), [u, v]) in red.iter_mut().zip(green.iter_mut()).zip(blue.iter_mut()).zip(samples) {
            [*red, *green, *blue] = chroma_shift(c, u, v);
        }
        count
    }

    /// Spreads the first `count` sample shifts over the pixels, `across` pixels each; returns how many it spread.
    fn spread_samples(&mut self, across: usize, count: usize) -> usize {
        let [red_samples, green_samples, blue_samples] = &self.samples;
        let samples = red_samples
            .iter()
            .zip(green_samples)
            .zip(blue_samples)
            .take(count)
            .map(|((&r, &g), &b)| [r, g, b]);
        let mut spread = 0;
        if across == 2 {
            let (red, red_last) = self.red.as_chunks_mut::<2>();
            let (green, green_last) = self.green.as_chunks_mut::<2>();
            let (blue, blue_last) = self.blue.as_chunks_mut::<2>();
            let mut samples = samples;
            for (((red, green), blue), [r, g, b]) in red.iter_mut().zip(green).zip(blue).zip(samples.by_ref()) {
                (*red, *green, *blue) = ([r; 2], [g; 2], [b; 2]);
                spread += 1;
            }
            if !red_last.is_empty()
                && let Some([r, g, b]) = samples.next()
            {
                red_last.fill(r);
                green_last.fill(g);
                blue_last.fill(b);
                spread += 1;
            }
            return spread;
        }
        let pixels = self
            .red
            .chunks_mut(across)
            .zip(self.green.chunks_mut(across))
            .zip(self.blue.chunks_mut(across));
        for (((red, green), blue), [r, g, b]) in pixels.zip(samples) {
            red.fill(r);
            green.fill(g);
            blue.fill(b);
            spread += 1;
        }
        spread
    }

    fn convert(&self, c: &Coefficients, line: &[u8], out: &mut [[u8; 4]]) {
        let shifts = self.red.iter().zip(&self.green).zip(&self.blue);
        for ((&y, out), ((&red, &green), &blue)) in line.iter().zip(out).zip(shifts) {
            let luma = c.y_scale * (f32::from(y) - c.y_offset);
            let pixel = lane(luma + red) | lane(luma - green) << 8 | lane(luma + blue) << 16;
            *out = (pixel | 0xff00_0000).to_le_bytes();
        }
    }
}

/// `channel` in float steps only, so the optimizer vectorizes it: adding `2^23` leaves the value rounded to the
/// nearest integer, ties to even, in the low bits, and a tie that went down is moved up.
pub(super) fn lane(value: f32) -> u32 {
    const WHOLE: f32 = 8_388_608.0;
    let value = value.clamp(0.0, 255.0);
    let shifted = value + WHOLE;
    let tie_down = value - (shifted - WHOLE) >= 0.5;
    (shifted.to_bits() + u32::from(tie_down)) & 0xff
}
