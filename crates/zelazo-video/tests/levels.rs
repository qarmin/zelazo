//! Levels of frames drawn shrunk: the mean of each block's Y, U and V, converted once.

use zelazo_video::{ColorMatrix, MAX_VIDEO_LEVEL, Orientation, Rotation, VideoFrame};

/// An I420 picture of `width` by `height` with luma and chroma varying across and down, its colors inside what RGB
/// holds (a pixel that clamps breaks the mean of the converted pixels, which the level does not follow).
fn varied(width: u32, height: u32) -> VideoFrame {
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let luma = (0..height).flat_map(|y| (0..width).map(move |x| (70 + (x * 5 + y * 3) % 100) as u8));
    let u = (0..ch).flat_map(|y| (0..cw).map(move |x| (108 + (x * 3 + y) % 40) as u8));
    let v = (0..ch).flat_map(|y| (0..cw).map(move |x| (148 - (x + y * 3) % 40) as u8));
    let data = luma.chain(u).chain(v).collect();
    VideoFrame::i420(width, height, data)
        .expect("an I420 frame")
        .with_matrix(ColorMatrix::Bt709Limited)
}

/// The mean of the converted pixels of every block: what a level approximates (exactly but for clamping and rounding,
/// as the conversion is affine).
fn mean_of_converted(frame: &VideoFrame, level: u32) -> Vec<u8> {
    let (width, height) = (frame.width() as usize, frame.height() as usize);
    let block = 1 << level;
    let rgba = frame.rgba8();
    let (lw, lh) = (width.div_ceil(block), height.div_ceil(block));
    let mut out = Vec::new();
    for y in 0..lh {
        for x in 0..lw {
            let mut sums = [0_u32; 3];
            let mut count = 0;
            for row in y * block..((y + 1) * block).min(height) {
                for column in x * block..((x + 1) * block).min(width) {
                    let at = (row * width + column) * 4;
                    for (sum, channel) in sums.iter_mut().zip(rgba.get(at..at + 3).unwrap_or_default()) {
                        *sum += u32::from(*channel);
                    }
                    count += 1;
                }
            }
            out.extend(sums.map(|sum| ((sum + count / 2) / count) as u8));
            out.push(255);
        }
    }
    out
}

#[test]
fn a_level_is_the_mean_of_the_converted_block_within_rounding() {
    for (width, height) in [(64, 32), (61, 33), (7, 5)] {
        let frame = varied(width, height);
        assert!(frame.has_levels());
        assert_eq!(frame.level_rgba8(0), None, "level 0 is rgba8");
        for level in 1..=3 {
            let pixels = frame.level_rgba8(level).expect("a level");
            let size = frame.level_size(level);
            assert_eq!(pixels.len(), size.0 as usize * size.1 as usize * 4);
            let expected = mean_of_converted(&frame, level);
            let apart = pixels.iter().zip(&expected).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(apart <= Some(3), "{width}x{height} level {level}: {apart:?}");
            let again = frame.level_rgba8(level).expect("a level");
            assert!(std::sync::Arc::ptr_eq(&pixels, &again), "converted once");
        }
    }
    assert_eq!(varied(61, 33).level_size(1), (31, 17));
    assert_eq!(
        varied(61, 33).level_size(MAX_VIDEO_LEVEL + 3),
        (2, 2),
        "no deeper than the deepest level"
    );
    assert!(!VideoFrame::rgba(2, 2, vec![0; 16]).unwrap().has_levels());
}

#[test]
fn a_turned_frame_shows_its_level_turned() {
    let upright = varied(20, 12);
    let level = 2;
    let (width, height) = upright.level_size(level);
    let stored = upright.level_rgba8(level).expect("a level");
    for rotation in [Rotation::Clockwise90, Rotation::Clockwise180, Rotation::Clockwise270] {
        let orientation = Orientation::turned(rotation).mirrored();
        let turned = upright.clone().with_orientation(orientation);
        let expected = orientation.apply(&stored, (width, height));
        assert_eq!(*turned.level_rgba8(level).expect("a level"), *expected, "{rotation:?}");
    }
}
