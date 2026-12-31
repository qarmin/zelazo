//! Three integer box passes per axis over a plane of 8-bit coverage, with nothing outside it.

/// Odd box width whose three passes have the variance of a Gaussian with sigma = blur / 2.
pub(super) fn box_width(blur: f32) -> usize {
    ((blur * blur + 1.0).sqrt().round() as usize).max(1) | 1
}

pub(super) fn box_blur(alpha: &mut [u8], width: usize, height: usize, box_width: usize) {
    blur_rows(alpha, width, box_width);
    let mut transposed = transpose(alpha, width, height);
    blur_rows(&mut transposed, height, box_width);
    alpha.copy_from_slice(&transpose(&transposed, height, width));
}

fn blur_rows(data: &mut [u8], row_len: usize, box_width: usize) {
    let Some(divisor) = Divisor::new(box_width) else {
        return;
    };
    let half = box_width / 2;
    let mut padded = vec![0u8; row_len + 2 * half];
    for row in data.chunks_exact_mut(row_len) {
        for _ in 0..3 {
            if let Some(middle) = padded.get_mut(half..half + row_len) {
                middle.copy_from_slice(row);
            }
            box_pass(&padded, row, half, divisor);
        }
    }
}

/// One moving average over `2 * half + 1` samples of `padded` (the row with `half` zeros on both sides), rounded to
/// nearest.
fn box_pass(padded: &[u8], target: &mut [u8], half: usize, divisor: Divisor) {
    let mut sum: u32 = padded.iter().take(2 * half).map(|&v| u32::from(v)).sum();
    let rounding = divisor.value / 2;
    let entering = padded.iter().skip(2 * half);
    for ((out, &entering), &leaving) in target.iter_mut().zip(entering).zip(padded) {
        sum += u32::from(entering);
        *out = divisor.divide(sum + rounding) as u8;
        sum -= u32::from(leaving);
    }
}

/// Division by a box width above one as a multiplication by its rounded-up 2^64 reciprocal, which is exact for every
/// u32 numerator (Lemire, Kaser, Kurz: "Faster Remainder by Direct Computation", 2019); `div` was most of a pass.
#[derive(Clone, Copy)]
struct Divisor {
    value: u32,
    reciprocal: u64,
}

impl Divisor {
    fn new(value: usize) -> Option<Self> {
        let value = u32::try_from(value).ok().filter(|&value| value > 1)?;
        Some(Self {
            value,
            reciprocal: u64::MAX / u64::from(value) + 1,
        })
    }

    fn divide(self, numerator: u32) -> u32 {
        ((u128::from(self.reciprocal) * u128::from(numerator)) >> 64) as u32
    }
}

fn transpose(data: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0; width * height];
    for (y, row) in data.chunks_exact(width).take(height).enumerate() {
        for (x, &value) in row.iter().enumerate() {
            if let Some(slot) = out.get_mut(x * height + y) {
                *slot = value;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reciprocal_divides_exactly() {
        for value in (3..=401).step_by(2) {
            let divisor = Divisor::new(value).unwrap();
            for numerator in 0..=257 * value as u32 {
                assert_eq!(
                    divisor.divide(numerator),
                    numerator / value as u32,
                    "{numerator} / {value}"
                );
            }
        }
        for value in [1001u32, 4095, 4097, 65_537, (1 << 24) - 1, u32::MAX] {
            let divisor = Divisor::new(value as usize).unwrap();
            for multiple in [1u32, 2, 255, 256, 4093, u32::MAX / value] {
                let Some(exact) = value.checked_mul(multiple) else {
                    continue;
                };
                for numerator in [exact - 1, exact, exact.saturating_add(1), u32::MAX] {
                    assert_eq!(divisor.divide(numerator), numerator / value, "{numerator} / {value}");
                }
            }
        }
        assert!(Divisor::new(1).is_none());
    }

    #[test]
    fn rows_blur_as_three_rounded_moving_averages_with_zeros_outside() {
        let row: Vec<u8> = (0..97u32).map(|i| (i * 7919 % 251) as u8).collect();
        for box_width in [1usize, 3, 5, 9, 31, 95, 195] {
            let mut expected = row.clone();
            for _ in 0..3 {
                let half = (box_width / 2) as isize;
                expected = (0..expected.len() as isize)
                    .map(|index| {
                        let sum: u32 = (index - half..=index + half)
                            .filter_map(|at| usize::try_from(at).ok().and_then(|at| expected.get(at)))
                            .map(|&v| u32::from(v))
                            .sum();
                        ((sum + box_width as u32 / 2) / box_width as u32) as u8
                    })
                    .collect();
            }
            let mut blurred = [row.clone(), row.clone()].concat();
            blur_rows(&mut blurred, row.len(), box_width);
            assert_eq!(blurred, [expected.clone(), expected].concat(), "box width {box_width}");
        }
    }
}
