use crate::frame::{Frame, RenderError};

/// How two frames of the same size differ; a pixel differs when any channel differs by more than the tolerance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub total: usize,
    pub differing: usize,
    pub max_delta: u8,
    /// Smallest box holding every differing pixel as (x, y, width, height).
    pub bounds: Option<(u32, u32, u32, u32)>,
}

impl Comparison {
    pub fn is_identical(&self) -> bool {
        self.differing == 0
    }

    pub fn percent(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.differing as f64 * 100.0 / self.total as f64
        }
    }
}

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

fn pixel_delta(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(left, right)| left.abs_diff(*right))
        .max()
        .unwrap_or(0)
}

pub fn compare(a: &Frame, b: &Frame, tolerance: u8) -> Result<Comparison, RenderError> {
    check_sizes(a, b)?;
    let width = a.width() as usize;
    let mut result = Comparison {
        total: width * a.height() as usize,
        differing: 0,
        max_delta: 0,
        bounds: None,
    };
    let mut extent: Option<(u32, u32, u32, u32)> = None;
    for (index, (left, right)) in a
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.data().as_chunks::<4>().0)
        .enumerate()
    {
        let delta = pixel_delta(left, right);
        result.max_delta = result.max_delta.max(delta);
        if delta > tolerance {
            result.differing += 1;
            let (x, y) = ((index % width) as u32, (index / width) as u32);
            extent = Some(extent.map_or((x, y, x, y), |(x0, y0, x1, y1)| {
                (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
            }));
        }
    }
    result.bounds = extent.map(|(x0, y0, x1, y1)| (x0, y0, x1 - x0 + 1, y1 - y0 + 1));
    Ok(result)
}

/// The first frame washed out to a quarter strength with every differing pixel in solid red.
pub fn diff_frame(a: &Frame, b: &Frame, tolerance: u8) -> Result<Frame, RenderError> {
    check_sizes(a, b)?;
    let mut out = Frame::new(a.width(), a.height())?;
    let (targets, _) = out.pixmap_mut().data_mut().as_chunks_mut::<4>();
    for ((target, left), right) in targets
        .iter_mut()
        .zip(a.data().as_chunks::<4>().0)
        .zip(b.data().as_chunks::<4>().0)
    {
        if pixel_delta(left, right) > tolerance {
            target.copy_from_slice(&[255, 0, 0, 255]);
        } else {
            let washed = |channel: u8| (u16::from(channel) / 4 + 191) as u8;
            *target = [washed(left[0]), washed(left[1]), washed(left[2]), 255];
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(width: u32, height: u32, rgb: [u8; 3]) -> Frame {
        let mut frame = Frame::new(width, height).unwrap();
        frame
            .pixmap_mut()
            .fill(tiny_skia::Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255));
        frame
    }

    fn poke(frame: &mut Frame, x: u32, y: u32, rgb: [u8; 3]) {
        let index = ((y * frame.width() + x) * 4) as usize;
        frame.pixmap_mut().data_mut()[index..index + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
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
            (2, 30, Some((2, 3, 5, 3)))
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
