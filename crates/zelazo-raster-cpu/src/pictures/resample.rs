//! A bitmap brought to the size a glyph is drawn at: each pixel is the mean of what it covers. The bitmaps of emoji fonts
//! are some eight times larger than a text, where a filter that reads a few neighbours leaves out most of the picture.

use super::Bitmap;

/// The source pixels one target pixel takes, from the first on, by weight.
struct Share {
    first: usize,
    weights: Vec<f32>,
}

/// What each of `length` target pixels takes of a row of `count` pixels lying from `start` on, `extent` long.
fn shares(length: u32, count: usize, (start, extent): (f32, f32)) -> Vec<Share> {
    let scale = count as f32 / extent;
    let whole = count as f32;
    (0..length)
        .map(|at| {
            let edge = |at: u32| (at as f32 - start) * scale;
            let (from, to) = (edge(at), edge(at + 1));
            let covered = (to.min(whole) - from.max(0.0)).max(0.0) / scale;
            if covered <= 0.0 {
                return Share {
                    first: 0,
                    weights: Vec::new(),
                };
            }
            // An enlarged bitmap is read over the width of one of its pixels, which blends neighbours.
            let (middle, half) = (f32::midpoint(from, to), (scale / 2.0).max(0.5));
            let (from, to) = (middle - half, middle + half);
            let last = count as i64 - 1;
            let (low, high) = (from.floor() as i64, to.ceil() as i64);
            let first = low.clamp(0, last) as usize;
            let mut weights = vec![0.0_f32; high.clamp(1, last + 1) as usize - first.min(last as usize)];
            for source in low..high {
                let part = (to.min((source + 1) as f32) - from.max(source as f32)).max(0.0);
                let inside = scale <= 1.0 || (0..=last).contains(&source);
                if let Some(weight) = weights.get_mut(source.clamp(0, last) as usize - first)
                    && inside
                {
                    *weight += part;
                }
            }
            let total: f32 = weights.iter().sum();
            for weight in &mut weights {
                *weight *= covered / total.max(f32::MIN_POSITIVE);
            }
            Share { first, weights }
        })
        .collect()
}

/// `source` over the box `[x, y, width, height]` of a clear picture of `width` x `height` pixels.
pub(super) fn resampled(source: &Bitmap, place: [f32; 4], (width, height): (u32, u32)) -> Vec<u8> {
    let across = shares(width, source.width, (place[0], place[2]));
    let down = shares(height, source.height, (place[1], place[3]));
    let mixed = |share: &Share, pixel: &dyn Fn(usize) -> [f32; 4]| {
        let mut sum = [0.0_f32; 4];
        for (offset, weight) in share.weights.iter().enumerate() {
            for (sum, channel) in sum.iter_mut().zip(pixel(share.first + offset)) {
                *sum += channel * weight;
            }
        }
        sum
    };
    let rows: Vec<Vec<[f32; 4]>> = source
        .pixels
        .chunks_exact(source.width)
        .take(source.height)
        .map(|row| {
            let pixel = |at: usize| row.get(at).map_or([0.0; 4], |pixel| pixel.map(f32::from));
            across.iter().map(|share| mixed(share, &pixel)).collect()
        })
        .collect();
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for share in &down {
        for column in 0..width as usize {
            let pixel = |at: usize| {
                rows.get(at)
                    .and_then(|row| row.get(column))
                    .copied()
                    .unwrap_or_default()
            };
            let [r, g, b, a] = mixed(share, &pixel).map(|channel| (channel + 0.5) as u8);
            // Rounded one by one, a color may come out a level over its alpha.
            pixels.extend([r.min(a), g.min(a), b.min(a), a]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmap(width: usize, pixels: &[[u8; 4]]) -> Bitmap {
        Bitmap {
            width,
            height: pixels.len() / width,
            pixels: pixels.to_vec(),
        }
    }

    const RED: [u8; 4] = [200, 0, 0, 200];
    const BLUE: [u8; 4] = [0, 0, 100, 100];

    #[test]
    fn a_pixel_is_the_mean_of_what_it_covers() {
        let source = bitmap(4, &[RED, BLUE, RED, RED, RED, BLUE, RED, RED]);
        let small = resampled(&source, [0.0, 0.0, 2.0, 1.0], (2, 1));
        assert_eq!(small, [100, 0, 50, 150, 200, 0, 0, 200]);
        let shifted = resampled(&source, [0.5, 0.0, 2.0, 1.0], (3, 1));
        assert_eq!(shifted[..4], [100, 0, 0, 100], "half covered, by the red half");
        assert_eq!(shifted[8..], [100, 0, 0, 100]);
    }

    #[test]
    fn a_bitmap_of_its_own_size_stays_as_it_is_and_an_enlarged_one_blends_between_its_pixels() {
        let source = bitmap(2, &[RED, BLUE]);
        assert_eq!(
            resampled(&source, [1.0, 0.0, 2.0, 1.0], (4, 1)),
            [[0; 4], RED, BLUE, [0; 4]].concat()
        );
        let large = resampled(&source, [0.0, 0.0, 8.0, 4.0], (8, 4));
        assert_eq!(large[..4], RED, "nothing fades at the edge");
        assert_eq!(large[28..32], BLUE);
        let reds: Vec<u8> = large[..32].chunks(4).map(|pixel| pixel[0]).collect();
        assert!(
            reds.is_sorted_by(|a, b| a >= b) && reds[3] < 200 && reds[4] > 0,
            "{reds:?}"
        );
    }
}
