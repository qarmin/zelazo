//! A backdrop: what the commands before it drew, blurred by a gaussian in two passes (across, then down), each
//! rounded to whole levels as the GPU's 8-bit textures between its passes round, and painted in its rounded box.

use std::sync::Arc;

use vello_cpu::Pixmap;
use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, MAX_BACKDROP_BLUR, Op, Radii, backdrop_reach};
use zelazo_theme::Color as ThemeColor;

use crate::{
    CpuRenderer,
    bounds::KeptBounds,
    canvas::Canvas,
    paths::rounded_corners,
    pixel::new_pixmap,
    renderer::{Pass, Surface, clear_region},
};

/// Whole pixels of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    /// The whole pixels `rect` touches, inside a frame of `size`.
    pub(crate) fn around(rect: Rect, size: (u32, u32)) -> Option<Self> {
        let clamp = |value: f32, most: u32| value.clamp(0.0, most as f32) as u32;
        let (left, top) = (clamp(rect.x.floor(), size.0), clamp(rect.y.floor(), size.1));
        let (right, bottom) = (clamp(rect.right().ceil(), size.0), clamp(rect.bottom().ceil(), size.1));
        (right > left && bottom > top).then_some(Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        })
    }

    pub(crate) fn rect(self) -> Rect {
        Rect::new(self.x as f32, self.y as f32, self.width as f32, self.height as f32)
    }

    /// `self` grown by `reach` on every side, inside a frame of `size`.
    pub(crate) fn grown(self, reach: f32, size: (u32, u32)) -> Option<Self> {
        let rect = self.rect();
        Self::around(
            Rect::new(
                rect.x - reach,
                rect.y - reach,
                rect.width + 2.0 * reach,
                rect.height + 2.0 * reach,
            ),
            size,
        )
    }
}

/// The standard deviation a backdrop is blurred with, and the taps on each side of a pixel.
pub(crate) fn kernel(blur: f32) -> (f32, i32) {
    let sigma = blur.clamp(0.0, MAX_BACKDROP_BLUR);
    (sigma, backdrop_reach(sigma) as i32)
}

/// The weights of the taps `-reach..=reach`, as the GPU computes them, not yet divided by their sum.
fn weights(sigma: f32, reach: i32) -> Vec<f32> {
    (-reach..=reach)
        .map(|tap| {
            let tap = tap as f32;
            (-0.5 * tap * tap / (sigma * sigma).max(1e-6)).exp()
        })
        .collect()
}

/// `under` (premultiplied, the whole frame) blurred over `shown`; pixels past the frame's edge repeat its edge.
pub(crate) fn blurred(under: &Pixmap, shown: Area, blur: f32) -> Option<Pixmap> {
    let (sigma, reach) = kernel(blur);
    let weights = weights(sigma, reach);
    let total: f32 = weights.iter().sum();
    let (width, height) = (i32::from(under.width()), i32::from(under.height()));
    let texels = under.data_as_u8_slice().as_chunks::<4>().0;
    let level = |sum: f32| round_level(sum / total);
    // Across: the rows the downward pass reads, the columns of `shown`.
    let (top, bottom) = ((shown.y as i32 - reach).max(0), (shown.y + shown.height) as i32 + reach);
    let bottom = bottom.min(height);
    let columns = shown.width as usize;
    let rows = (bottom - top).max(0) as usize;
    let mut across = vec![[0.0_f32; 4]; columns * rows];
    // A row of the frame with its edge pixel repeated `reach` times either side, so every tap is a plain read.
    let mut padded = vec![[0.0_f32; 4]; columns + 2 * reach as usize];
    for (y, out) in (top..bottom).zip(across.chunks_exact_mut(columns.max(1))) {
        for (offset, texel) in padded.iter_mut().enumerate() {
            let x = (shown.x as i32 + offset as i32 - reach).clamp(0, width - 1);
            let at = (y * width + x) as usize;
            *texel = texels.get(at).copied().unwrap_or_default().map(f32::from);
        }
        for (column, pixel) in out.iter_mut().enumerate() {
            let mut sums = [0.0_f32; 4];
            let taps = padded.get(column..).unwrap_or_default();
            for (weight, texel) in weights.iter().zip(taps) {
                for (sum, channel) in sums.iter_mut().zip(texel) {
                    *sum += weight * channel;
                }
            }
            *pixel = sums.map(|sum| f32::from(level(sum)));
        }
    }
    let mut out = new_pixmap(shown.width, shown.height)?;
    let last_row = rows.max(1) as i32 - 1;
    let mut sums = vec![[0.0_f32; 4]; columns];
    for (row, target) in (0..shown.height as i32).zip(
        out.data_as_u8_slice_mut()
            .as_chunks_mut::<4>()
            .0
            .chunks_exact_mut(columns.max(1)),
    ) {
        let y = shown.y as i32 + row;
        sums.fill([0.0; 4]);
        for (tap, weight) in (-reach..=reach).zip(&weights) {
            // Rows past the frame repeat its edge, as the GPU's clamped loads do.
            let from = ((y + tap).clamp(0, height - 1) - top).clamp(0, last_row) as usize;
            let Some(source) = across.get(from * columns..(from + 1) * columns) else {
                continue;
            };
            for (sum, texel) in sums.iter_mut().zip(source) {
                for (total, channel) in sum.iter_mut().zip(texel) {
                    *total += weight * channel;
                }
            }
        }
        for (pixel, sum) in target.iter_mut().zip(&sums) {
            *pixel = sum.map(level);
        }
    }
    out.recompute_may_have_transparency();
    Some(out)
}

/// Every premultiplied pixel multiplied by `tint` premultiplied, as the GPU multiplies a texel by a quad's color.
fn tinted(pixmap: &mut Pixmap, tint: ThemeColor) {
    if tint == ThemeColor::white() {
        return;
    }
    let alpha = f32::from(tint.a) / 255.0;
    let factors = [tint.r, tint.g, tint.b, u8::MAX].map(|channel| f32::from(channel) / 255.0 * alpha);
    for pixel in pixmap.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
        for (channel, factor) in pixel.iter_mut().zip(factors) {
            *channel = round_level(f32::from(*channel) * factor);
        }
    }
    pixmap.recompute_may_have_transparency();
}

/// `value.round()` clamped to a level, for a value of zero or more, without the `roundf` call baseline `x86_64` makes:
/// the fraction left by truncation is exact below 2^23.
fn round_level(value: f32) -> u8 {
    let whole = value.min(255.0) as u32;
    (whole + u32::from(value - whole as f32 >= 0.5)).min(255) as u8
}

/// `blurred`, the pixels of `shown`, painted in `rect` with its rounded corners, over what `surface` has there.
pub(crate) fn paint(surface: &mut Surface<'_>, blurred: Pixmap, shown: Area, (rect, radii): (Rect, Radii)) {
    if let Some(path) = rounded_corners(rect, radii) {
        surface
            .canvas
            .fill_path_with_pixels(&path, &Arc::new(blurred), (shown.x as i32, shown.y as i32));
    }
}

impl CpuRenderer {
    /// The backdrop at `index`: the commands before it drawn again over the background within its reach, on a
    /// frame of their own, blurred and painted in its box.
    pub(crate) fn draw_backdrop(
        &mut self,
        surface: &mut Surface<'_>,
        (list, bounds): (&DisplayList, &KeptBounds),
        pass: &mut Pass<'_>,
        index: usize,
    ) {
        let Some(command) = list.commands.get(index) else {
            return;
        };
        let Op::Backdrop {
            rect,
            radii,
            blur,
            tint,
        } = command.op
        else {
            return;
        };
        let size = surface.size();
        let visible = surface
            .canvas
            .clip()
            .rect()
            .map_or(Some(rect), |clip| clip.intersect(rect))
            .and_then(|visible| surface.region.map_or(Some(visible), |region| visible.intersect(region)));
        let Some(shown) = visible.and_then(|visible| Area::around(visible, size)) else {
            return;
        };
        let Some(read) = shown.grown(kernel(blur).1 as f32, size) else {
            return;
        };
        let mut under = match self.spare_under.take() {
            Some(under) if (u32::from(under.width()), u32::from(under.height())) == size => under,
            _ => match new_pixmap(size.0, size.1) {
                Some(under) => under,
                None => return,
            },
        };
        let read = read.rect();
        clear_region(&mut under, read, pass.background);
        let mut canvas = self.spare_canvas.take().unwrap_or_else(|| Canvas::new(self.level));
        canvas.begin_region(read, size);
        let mut below = Surface {
            pixmap: &mut under,
            canvas: &mut canvas,
            region: Some(read),
        };
        self.draw_range(&mut below, (list, bounds), pass, 0..index);
        below.sync();
        if let Some(mut blurred) = blurred(&under, shown, blur) {
            tinted(&mut blurred, tint);
            paint(surface, blurred, shown, (rect, radii));
        }
        self.spare_canvas = Some(canvas);
        self.spare_under = Some(under);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_color_stays_itself_and_an_edge_spreads_over_the_reach() {
        let mut under = Pixmap::new(40, 10);
        crate::pixel::fill_pixmap(&mut under, [200, 100, 50, 255]);
        let shown = Area {
            x: 5,
            y: 2,
            width: 10,
            height: 4,
        };
        let flat = blurred(&under, shown, 2.0).unwrap();
        assert!(
            flat.data_as_u8_slice()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [200, 100, 50, 255])
        );
        for row in under.data_as_u8_slice_mut().as_chunks_mut::<{ 40 * 4 }>().0 {
            row[20 * 4..]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|pixel| pixel.copy_from_slice(&[0, 0, 0, 255]));
        }
        let edge = Area {
            x: 10,
            y: 0,
            width: 20,
            height: 10,
        };
        let spread = blurred(&under, edge, 2.0).unwrap();
        let red = |x: u32| spread.data_as_u8_slice()[((5 * 20 + (x - 10)) * 4) as usize];
        assert_eq!((red(10), red(29)), (200, 0), "beyond the reach of the edge");
        assert!(
            red(19) > 100 && red(19) < 200 && red(20) > 0 && red(20) < 100,
            "{} {}",
            red(19),
            red(20)
        );
    }

    #[test]
    fn a_level_is_rounded_as_round_does_around_every_half_and_whole() {
        for step in 0..=300 * 4096 {
            let centre = step as f32 / 4096.0;
            let mut value = centre;
            for _ in 0..16 {
                let expected = value.round().clamp(0.0, 255.0) as u8;
                assert_eq!(round_level(value), expected, "{value}");
                value = value.next_up();
            }
        }
    }

    #[test]
    fn areas_are_whole_pixels_inside_the_frame() {
        let area = Area::around(Rect::new(-2.5, 3.2, 10.0, 4.0), (6, 6)).unwrap();
        assert_eq!((area.x, area.y, area.width, area.height), (0, 3, 6, 3));
        assert_eq!(Area::around(Rect::new(7.0, 0.0, 2.0, 2.0), (6, 6)), None);
        let grown = Area::around(Rect::new(2.0, 2.0, 1.0, 1.0), (6, 6))
            .unwrap()
            .grown(1.0, (6, 6))
            .unwrap();
        assert_eq!((grown.x, grown.y, grown.width, grown.height), (1, 1, 3, 3));
    }
}
