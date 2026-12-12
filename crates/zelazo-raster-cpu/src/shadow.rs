use tiny_skia::{Color, FillRule, Paint, Pixmap, Transform};
use zelazo_layout::Rect;
use zelazo_scene::{Radii, shadow_reach};
use zelazo_theme::Shadow;

use crate::shapes::rounded_corners;

/// Largest shadow bitmap in pixels; a larger one is almost certainly a wrong number.
const MAX_AREA: u64 = 16 * 1024 * 1024;

/// A shadow's coverage as 8-bit alpha, positioned in window pixels.
#[derive(Debug, PartialEq, Eq)]
pub struct ShadowBitmap {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

/// Coverage of `rect` (its corners rounded by `radii`) moved by the shadow offset, grown by the spread and
/// blurred. The blur is three integer box passes per axis, which approximates a Gaussian and gives the same bytes
/// everywhere.
pub fn render_shadow(rect: Rect, radii: Radii, shadow: &Shadow) -> Option<ShadowBitmap> {
    let reach = shadow_reach(shadow);
    let left = (rect.x + shadow.x - reach).floor();
    let top = (rect.y + shadow.y - reach).floor();
    let width = (rect.right() + shadow.x + reach).ceil() - left;
    let height = (rect.bottom() + shadow.y + reach).ceil() - top;
    if width < 1.0 || height < 1.0 || (width as u64) * (height as u64) > MAX_AREA {
        return None;
    }
    let (width, height) = (width as u32, height as u32);
    let spread = shadow.spread;
    let shape = Rect::new(
        rect.x + shadow.x - spread - left,
        rect.y + shadow.y - spread - top,
        rect.width + 2.0 * spread,
        rect.height + 2.0 * spread,
    );
    let mut alpha = coverage(width, height, shape, radii.grown(spread))?;
    if shadow.blur > 0.0 {
        box_blur(&mut alpha, width as usize, height as usize, box_width(shadow.blur));
    }
    Some(ShadowBitmap {
        x: left as i32,
        y: top as i32,
        width,
        height,
        alpha,
    })
}

/// Pixels of the shadow color with the bitmap as alpha, ready to be drawn as an image; `None` if the sizes disagree.
pub fn tint(bitmap: &ShadowBitmap, color: Color) -> Option<Pixmap> {
    let channel = |value: f32, alpha: u32| ((value * 255.0 * alpha as f32 / 255.0).round() as u32).min(alpha) as u8;
    let opacity = (color.alpha() * 255.0).round() as u32;
    let pixels: [[u8; 4]; 256] = std::array::from_fn(|coverage| {
        let alpha = (coverage as u32 * opacity + 127) / 255;
        [
            channel(color.red(), alpha),
            channel(color.green(), alpha),
            channel(color.blue(), alpha),
            alpha as u8,
        ]
    });
    let data = bitmap
        .alpha
        .iter()
        .flat_map(|&coverage| pixels.get(usize::from(coverage)).copied().unwrap_or_default())
        .collect();
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(bitmap.width, bitmap.height)?)
}

fn coverage(width: u32, height: u32, shape: Rect, radii: Radii) -> Option<Vec<u8>> {
    let mut pixmap = Pixmap::new(width, height)?;
    if let Some(path) = rounded_corners(shape, radii) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 255);
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
    Some(pixmap.pixels().iter().map(|pixel| pixel.alpha()).collect())
}

/// Odd box width whose three passes have the variance of a Gaussian with sigma = blur / 2.
fn box_width(blur: f32) -> usize {
    ((blur * blur + 1.0).sqrt().round() as usize).max(1) | 1
}

fn box_blur(alpha: &mut [u8], width: usize, height: usize, box_width: usize) {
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
    use zelazo_theme::Color as ThemeColor;

    use super::*;

    fn shadow(blur: f32, spread: f32) -> Shadow {
        Shadow {
            x: 0.0,
            y: 0.0,
            blur,
            spread,
            color: ThemeColor::rgba(0, 0, 0, 200),
        }
    }

    fn at(bitmap: &ShadowBitmap, x: i32, y: i32) -> u8 {
        let (column, row) = ((x - bitmap.x) as usize, (y - bitmap.y) as usize);
        bitmap
            .alpha
            .get(row * bitmap.width as usize + column)
            .copied()
            .unwrap_or(0)
    }

    #[test]
    fn without_blur_the_shadow_is_the_hard_shape() {
        let bitmap = render_shadow(Rect::new(10.0, 10.0, 20.0, 20.0), Radii::ZERO, &shadow(0.0, 0.0)).unwrap();
        assert_eq!((at(&bitmap, 10, 10), at(&bitmap, 29, 29)), (255, 255));
        assert_eq!((at(&bitmap, 9, 15), at(&bitmap, 30, 15)), (0, 0));
    }

    #[test]
    fn blur_fades_smoothly_symmetrically_and_stays_inside_the_reach() {
        let bitmap = render_shadow(Rect::new(40.0, 40.0, 40.0, 40.0), Radii::ZERO, &shadow(8.0, 0.0)).unwrap();
        let row: Vec<u8> = (30..90).map(|x| at(&bitmap, x, 60)).collect();
        assert!(
            row.windows(2).take(25).all(|pair| pair[1] >= pair[0]),
            "rising towards the box: {row:?}"
        );
        let mirrored: Vec<u8> = row.iter().rev().copied().collect();
        assert_eq!(
            row, mirrored,
            "pixels 30..90 mirror around the box centre between 59 and 60"
        );
        assert_eq!(at(&bitmap, 60, 60), 255);
        let edge = at(&bitmap, 40, 60);
        assert!((100..=160).contains(&edge), "half way at the edge: {edge}");
        assert_eq!(bitmap.alpha.first().copied(), Some(0));
        assert!(i64::from(bitmap.x) <= 40 - 8 && bitmap.width >= 40 + 16);
    }

    #[test]
    fn a_blurred_shadow_of_a_tiny_box_never_gets_brighter_than_its_source() {
        let bitmap = render_shadow(Rect::new(20.0, 20.0, 2.0, 2.0), Radii::ZERO, &shadow(10.0, 0.0)).unwrap();
        assert!(bitmap.alpha.iter().all(|&v| v < 40), "{:?}", bitmap.alpha.iter().max());
        assert!(bitmap.alpha.iter().any(|&v| v > 0));
    }

    #[test]
    fn spread_and_offset_move_the_edges() {
        let mut spread = shadow(0.0, 4.0);
        spread.x = 3.0;
        let bitmap = render_shadow(Rect::new(20.0, 20.0, 10.0, 10.0), Radii::ZERO, &spread).unwrap();
        assert_eq!(
            (at(&bitmap, 19, 25), at(&bitmap, 18, 25)),
            (255, 0),
            "left edge: 20 + 3 - 4 = 19"
        );
        assert_eq!(
            (at(&bitmap, 36, 25), at(&bitmap, 37, 25)),
            (255, 0),
            "right edge: 30 + 3 + 4 = 37"
        );
    }

    #[test]
    fn absurd_sizes_are_refused() {
        assert!(render_shadow(Rect::new(0.0, 0.0, 1.0e6, 1.0e6), Radii::ZERO, &shadow(0.0, 0.0)).is_none());
    }

    #[test]
    fn tinting_scales_the_color_by_coverage_and_alpha() {
        let bitmap = ShadowBitmap {
            x: 0,
            y: 0,
            width: 2,
            height: 1,
            alpha: vec![255, 0],
        };
        let pixmap = tint(&bitmap, Color::from_rgba8(255, 0, 0, 200)).unwrap();
        assert_eq!(pixmap.data(), &[200, 0, 0, 200, 0, 0, 0, 0]);
    }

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
