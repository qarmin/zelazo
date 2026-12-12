//! A video frame drawn by the CPU renderer at another size than its own.

use tiny_skia::Pixmap;
use zelazo_ir::MediaFit;
use zelazo_layout::Rect;
use zelazo_video::{PixelFormat, VideoFrame};

use crate::media::draw_whole_pixels;
use crate::renderer::Surface;

/// How the CPU renderer scales a video frame into its box. Bilinear is the reference the GPU renderers match;
/// nearest takes for each pixel the frame's pixel under its centre, a copy of whole pixels instead of four samples
/// blended in floating point, which a CPU without SIMD for tiny-skia (32-bit Arm) needs: a 640x360 camera on a
/// 1024-pixel wide window drew at one frame a second on a Cortex-A9.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoScaling {
    #[default]
    Bilinear,
    Nearest,
}

/// Draws `frame` scaled by nearest pixels into `rect` as `fit` places it; `false` when it cannot (a frame with
/// alpha, a place not on whole pixels), and the caller draws it the reference way.
pub(crate) fn draw_nearest(
    surface: &mut Surface<'_>,
    (rect, fit): (Rect, MediaFit),
    frame: &VideoFrame,
    scratch: &mut Option<Pixmap>,
) -> bool {
    if frame.format() == PixelFormat::Rgba8 {
        return false;
    }
    let shown_size = frame.displayed_size();
    let [x, y, width, height] = fit.place([rect.x, rect.y, rect.width, rect.height], shown_size);
    if ![x, y, width, height].into_iter().all(|value| value.fract() == 0.0) || width < 1.0 || height < 1.0 {
        return false;
    }
    let Some(shown) = rect.intersect(Rect::new(x, y, width, height)) else {
        return true;
    };
    let size = (width as u32, height as u32);
    if scratch
        .as_ref()
        .is_none_or(|pixmap| (pixmap.width(), pixmap.height()) != size)
    {
        *scratch = Pixmap::new(size.0, size.1);
    }
    let Some(target) = scratch.as_mut() else {
        return false;
    };
    // A frame drawn smaller than it is converts only the pixels it shows; a larger one is converted whole once.
    if u64::from(size.0) * u64::from(size.1) < u64::from(shown_size.0) * u64::from(shown_size.1) {
        frame.nearest_into(size, target.data_mut());
    } else {
        scale_nearest(frame.rgba8(), shown_size, target);
    }
    draw_whole_pixels(surface, shown, (x, y), target.as_ref());
    true
}

/// `source` (opaque RGBA rows of `size`) into all of `target`, each target pixel the source pixel under its centre.
fn scale_nearest(source: &[u8], (source_width, source_height): (u32, u32), target: &mut Pixmap) {
    let (width, height) = (target.width() as usize, target.height() as usize);
    let (source_width, source_height) = (source_width as usize, source_height as usize);
    let columns: Vec<usize> = (0..width)
        .map(|column| ((2 * column + 1) * source_width / (2 * width)).min(source_width - 1))
        .collect();
    let stride = width * 4;
    let data = target.data_mut();
    let mut previous: Option<usize> = None;
    for row in 0..height {
        let from = ((2 * row + 1) * source_height / (2 * height)).min(source_height - 1);
        let start = row * stride;
        if let Some(last) = previous.filter(|_| previous_row_was(from, row, height, source_height)) {
            data.copy_within(last..last + stride, start);
            previous = Some(start);
            continue;
        }
        let line = source
            .get(from * source_width * 4..(from + 1) * source_width * 4)
            .unwrap_or_default();
        if let Some(out) = data.get_mut(start..start + stride) {
            for (pixel, &column) in out.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                if let Some(source) = line
                    .get(column * 4..column * 4 + 4)
                    .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
                {
                    *pixel = source;
                }
            }
        }
        previous = Some(start);
    }
}

/// Whether the row before `row` sampled the same source row `from`.
fn previous_row_was(from: usize, row: usize, height: usize, source_height: usize) -> bool {
    row > 0 && ((2 * row - 1) * source_height / (2 * height)).min(source_height - 1) == from
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_takes_the_pixel_under_each_centre() {
        let source: Vec<u8> = (0..2 * 2).flat_map(|pixel| [pixel * 10, 0, 0, 255]).collect();
        let mut target = Pixmap::new(4, 3).unwrap();
        scale_nearest(&source, (2, 2), &mut target);
        let reds: Vec<u8> = target.data().chunks(4).map(|pixel| pixel[0]).collect();
        assert_eq!(reds, [0, 0, 10, 10, 20, 20, 30, 30, 20, 20, 30, 30]);
        let mut smaller = Pixmap::new(1, 1).unwrap();
        scale_nearest(&source, (2, 2), &mut smaller);
        assert_eq!(&smaller.data()[..4], &[30, 0, 0, 255]);
    }
}
