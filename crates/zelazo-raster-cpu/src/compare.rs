pub use imagia::proc::Comparison;
/// A box of whole pixels, the bounds of the differences in a [`Comparison`].
pub use imagia::proc::Rect as PixelRect;

use crate::frame::{Frame, RenderError};

const RGBA: usize = 4;

fn check_sizes(a: &Frame, b: &Frame) -> Result<(), RenderError> {
    if (a.width(), a.height()) == (b.width(), b.height()) {
        return Ok(());
    }
    Err(RenderError::SizeMismatch {
        left_width: a.width(),
        left_height: a.height(),
        right_width: b.width(),
        right_height: b.height(),
    })
}

fn compare_error(error: &imagia::Error) -> RenderError {
    RenderError::Compare(error.to_string())
}

/// How two frames of the same size differ; a pixel differs when any channel differs by more than the tolerance.
pub fn compare(a: &Frame, b: &Frame, tolerance: u8) -> Result<Comparison, RenderError> {
    check_sizes(a, b)?;
    imagia::proc::compare_u8(a.width(), RGBA, a.data(), b.data(), tolerance).map_err(|error| compare_error(&error))
}

/// The first frame washed out to a quarter strength with every differing pixel in solid red.
pub fn diff_frame(a: &Frame, b: &Frame, tolerance: u8) -> Result<Frame, RenderError> {
    check_sizes(a, b)?;
    let mut out = Frame::new(a.width(), a.height())?;
    let target = out.pixmap_mut().data_as_u8_slice_mut();
    imagia::proc::write_diff_u8(a.width(), RGBA, a.data(), b.data(), tolerance, target)
        .map_err(|error| compare_error(&error))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(width: u32, height: u32, rgb: [u8; 3]) -> Frame {
        let mut frame = Frame::new(width, height).unwrap();
        crate::pixel::fill_pixmap(frame.pixmap_mut(), [rgb[0], rgb[1], rgb[2], 255]);
        frame
    }

    fn poke(frame: &mut Frame, x: u32, y: u32, rgb: [u8; 3]) {
        let index = ((y * frame.width() + x) * 4) as usize;
        frame.pixmap_mut().data_as_u8_slice_mut()[index..index + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }

    #[test]
    fn identical_frames_have_no_differences() {
        let comparison = compare(&filled(4, 3, [9, 9, 9]), &filled(4, 3, [9, 9, 9]), 0).unwrap();
        assert!(comparison.is_identical() && comparison.bounds.is_none());
        assert_eq!((comparison.total, comparison.max_delta), (12, 0));
    }

    #[test]
    fn changed_pixels_are_counted_boxed_and_respect_the_tolerance() {
        let base = filled(10, 10, [100, 100, 100]);
        let mut changed = base.clone();
        poke(&mut changed, 2, 3, [110, 100, 100]);
        poke(&mut changed, 6, 5, [100, 100, 130]);
        let strict = compare(&base, &changed, 0).unwrap();
        assert_eq!(
            (strict.differing, strict.max_delta, strict.bounds),
            (2, 30, Some(PixelRect::new(2, 3, 5, 3)))
        );
        assert_eq!(compare(&base, &changed, 10).unwrap().differing, 1);
        assert_eq!(compare(&base, &changed, 30).unwrap().differing, 0);
        assert!((strict.percent() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn different_sizes_cannot_be_compared() {
        let result = compare(&filled(2, 2, [0; 3]), &filled(3, 2, [0; 3]), 0);
        assert!(matches!(
            result,
            Err(RenderError::SizeMismatch {
                left_width: 2,
                right_width: 3,
                ..
            })
        ));
    }

    #[test]
    fn the_diff_frame_marks_only_differences_in_red() {
        let base = filled(3, 1, [0, 0, 0]);
        let mut changed = base.clone();
        poke(&mut changed, 1, 0, [255, 255, 255]);
        let diff = diff_frame(&base, &changed, 0).unwrap();
        assert_eq!(diff.pixel(1, 0), Some([255, 0, 0, 255]));
        assert_eq!(diff.pixel(0, 0), Some([191, 191, 191, 255]));
    }
}
