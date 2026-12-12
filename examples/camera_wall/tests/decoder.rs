use imagia::{ColorType, Encode, Image, Subsampling};
use zelazo_example_camera_wall::decoder::{MjpegDecoder, MjpegError, MjpegOutput, i420_from_ycbcr};
use zelazo_video::{ColorMatrix, PixelFormat};

/// Smooth gradients survive JPEG almost unchanged, so the decoded frame can be held to a tight bound.
fn gradient(width: u32, height: u32) -> Vec<u8> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| [(x * 255 / width) as u8, (y * 255 / height) as u8, 128])
        .collect()
}

fn encode(rgb: &[u8], width: u32, height: u32, subsampling: Subsampling) -> Vec<u8> {
    Image::from_u8(width, height, ColorType::Rgb, rgb.to_vec())
        .and_then(|image| {
            image.encode(Encode::Jpeg {
                quality: 95,
                subsampling,
            })
        })
        .expect("a JPEG")
}

/// What MJPEG cameras send: the frame without its Huffman tables, which the standard ones replace.
fn without_huffman_tables(jpeg: &[u8]) -> Vec<u8> {
    let mut out = jpeg.get(..2).expect("SOI").to_vec();
    let mut rest = jpeg.get(2..).expect("segments");
    while let [0xFF, kind, high, low, ..] = *rest {
        if kind == 0xDA {
            break;
        }
        let (segment, after) = rest.split_at(2 + usize::from(u16::from_be_bytes([high, low])));
        if kind != 0xC4 {
            out.extend_from_slice(segment);
        }
        rest = after;
    }
    out.extend_from_slice(rest);
    out
}

fn worst_channel_error(rgb: &[u8], rgba: &[u8]) -> u8 {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .zip(rgba.as_chunks::<4>().0)
        .flat_map(|(a, b)| a.iter().zip(b).map(|(&a, &b)| a.abs_diff(b)))
        .max()
        .unwrap_or(0)
}

#[test]
fn colour_frames_come_out_as_full_range_i420_close_to_the_source() {
    let mut decoder = MjpegDecoder::new();
    for sampling in [Subsampling::S420, Subsampling::S422, Subsampling::S444] {
        let (width, height) = (61, 33);
        let rgb = gradient(width, height);
        let frame = decoder.decode(&encode(&rgb, width, height, sampling)).unwrap();
        assert_eq!(
            (frame.format(), frame.matrix(), frame.width(), frame.height()),
            (PixelFormat::I420, ColorMatrix::Bt601Full, width, height)
        );
        let error = worst_channel_error(&rgb, frame.rgba8());
        assert!(error <= 12, "{sampling:?}: worst channel off by {error}");
    }
}

#[test]
fn a_frame_without_huffman_tables_decodes_like_the_whole_jpeg() {
    let rgb = gradient(32, 16);
    let jpeg = encode(&rgb, 32, 16, Subsampling::S422);
    let stripped = without_huffman_tables(&jpeg);
    assert!(stripped.len() < jpeg.len(), "the tables were there to strip");
    let mut decoder = MjpegDecoder::new();
    assert_eq!(decoder.decode(&stripped).unwrap(), decoder.decode(&jpeg).unwrap());
}

#[test]
fn grey_frames_are_grey_planes_and_garbage_is_an_error() {
    let jpeg = Image::from_u8(8, 4, ColorType::Gray, vec![200; 8 * 4])
        .and_then(|image| {
            image.encode(Encode::Jpeg {
                quality: 90,
                subsampling: Subsampling::S444,
            })
        })
        .unwrap();
    let frame = MjpegDecoder::new().decode(&jpeg).unwrap();
    assert_eq!((frame.format(), frame.planes().len()), (PixelFormat::Gray8, 1));
    assert!(frame.planes()[0].data().iter().all(|&y| y.abs_diff(200) <= 2));
    assert!(
        frame
            .rgba8()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|&[r, g, b, _]| r == g && g == b)
    );

    assert!(matches!(
        MjpegDecoder::new().decode(b"not a jpeg"),
        Err(MjpegError::Decode(_))
    ));
}

#[test]
fn chroma_is_the_average_of_each_two_by_two_block_and_of_what_an_odd_edge_has() {
    // 3x1: Y, Cb, Cr per pixel.
    let interleaved = [10, 100, 200, 20, 110, 210, 30, 50, 60];
    assert_eq!(i420_from_ycbcr(&interleaved, 3, 1), [10, 20, 30, 105, 50, 205, 60]);
}

#[test]
fn rgba_output_is_the_same_picture_in_four_bytes_per_pixel() {
    let rgb = gradient(40, 20);
    let jpeg = encode(&rgb, 40, 20, Subsampling::S422);
    let frame = MjpegDecoder::with_output(MjpegOutput::Rgba).decode(&jpeg).unwrap();
    assert_eq!(frame.format(), PixelFormat::Rgba8);
    let i420 = MjpegDecoder::new().decode(&jpeg).unwrap();
    assert!(worst_channel_error(&rgb, frame.rgba8()) <= 12);
    let apart = frame
        .rgba8()
        .iter()
        .zip(i420.rgba8())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(apart <= Some(8), "{apart:?}");
}

#[test]
fn frames_are_decoded_into_the_buffers_of_the_pool_that_come_back_when_dropped() {
    let rgb = gradient(48, 24);
    let jpeg = encode(&rgb, 48, 24, Subsampling::S422);
    for output in [MjpegOutput::I420, MjpegOutput::Rgba] {
        let mut decoder = MjpegDecoder::with_output(output);
        let shown = decoder.decode(&jpeg).unwrap();
        for _ in 0..10 {
            decoder.decode(&jpeg).unwrap();
        }
        assert_eq!(
            (decoder.buffers().taken(), decoder.buffers().made()),
            (11, 2),
            "{output:?}: one held by the shown frame, one going round"
        );
        drop(shown);
        assert_eq!(decoder.buffers().free(), 2, "{output:?}");
    }
}

#[test]
fn the_jpeg_is_decoded_as_small_as_still_covers_the_tile() {
    let (width, height) = (640, 360);
    let rgb = gradient(width, height);
    for (sampling, output) in [
        (Subsampling::S420, MjpegOutput::I420),
        (Subsampling::S422, MjpegOutput::I420),
        (Subsampling::S420, MjpegOutput::Rgba),
    ] {
        let jpeg = encode(&rgb, width, height, sampling);
        let mut decoder = MjpegDecoder::with_output(output);
        for (at_least, size) in [
            (None, (640, 360)),
            (Some((150, 80)), (160, 90)),
            (Some((161, 80)), (320, 180)),
            (Some((300, 200)), (640, 360)),
            (Some((2000, 2000)), (640, 360)),
            (Some((10, 10)), (80, 45)),
        ] {
            decoder.set_at_least(at_least);
            let frame = decoder.decode(&jpeg).unwrap();
            assert_eq!(
                (frame.width(), frame.height()),
                size,
                "{sampling:?} {output:?} {at_least:?}"
            );
            let full = MjpegDecoder::with_output(MjpegOutput::Rgba).decode(&jpeg).unwrap();
            let (fx, fy) = (width / size.0, height / size.1);
            let error = (0..size.1)
                .flat_map(|y| (0..size.0).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let at = |w: u32, x: u32, y: u32| (y * w + x) as usize * 4;
                    let small = &frame.rgba8()[at(size.0, x, y)..][..3];
                    let large = &full.rgba8()[at(width, x * fx + fx / 2, y * fy + fy / 2)..][..3];
                    small.iter().zip(large).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
                })
                .max();
            assert!(error <= Some(12), "{sampling:?} {output:?} {at_least:?}: {error:?}");
        }
    }
}
