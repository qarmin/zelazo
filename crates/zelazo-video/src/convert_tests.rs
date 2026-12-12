use super::lanes::lane;
use super::*;
use crate::format::{Chroma, ColorMatrix, PixelFormat};
use crate::frame::VideoFrame;
use crate::plane::PlaneLayout;

#[test]
fn the_integer_rounding_matches_round_for_every_value_a_conversion_can_reach() {
    let mut value = -300.0_f32;
    while value < 600.0 {
        assert_eq!(channel(value), value.round().clamp(0.0, 255.0) as u8, "{value}");
        value += 0.0625;
    }
    for exact in [0.5_f32, 1.5, 2.5, 254.5, 255.5, 0.499_999_97, 127.500_01, -0.5, -0.4] {
        assert_eq!(channel(exact), exact.round().clamp(0.0, 255.0) as u8, "{exact}");
    }
}

#[test]
fn the_float_rounding_of_a_row_equals_the_integer_rounding_around_every_half_and_whole() {
    let mut value = -300.0_f32;
    while value < 600.0 {
        assert_eq!(lane(value), u32::from(channel(value)), "{value}");
        value += 1.0 / 4096.0;
    }
    for whole in -2..=257 {
        for centre in [whole as f32, whole as f32 + 0.5] {
            let (mut below, mut above) = (centre, centre);
            for _ in 0..64 {
                for value in [below, above] {
                    assert_eq!(lane(value), u32::from(channel(value)), "{value}");
                }
                (below, above) = (below.next_down(), above.next_up());
            }
        }
    }
}

#[test]
fn grey_stays_grey_and_primaries_come_out_where_the_standards_put_them() {
    let full = ColorMatrix::Bt601Full.coefficients();
    assert_eq!(yuv_pixel(&full, 128, 128, 128), [128, 128, 128, 255]);
    assert_eq!(yuv_pixel(&full, 76, 85, 255), [254, 0, 0, 255], "JPEG red");
    let limited = ColorMatrix::Bt709Limited.coefficients();
    assert_eq!(yuv_pixel(&limited, 16, 128, 128), [0, 0, 0, 255]);
    assert_eq!(yuv_pixel(&limited, 235, 128, 128), [255, 255, 255, 255]);
    assert_eq!(
        yuv_pixel(&limited, 63, 102, 240),
        [255, 1, 0, 255],
        "BT.709 red, the 8-bit triple is rounded"
    );
}

#[test]
fn every_converted_pixel_equals_yuv_pixel_of_its_luma_and_block_chroma() {
    for (width, height) in [(257, 9), (1031, 1023)] {
        converts_like_yuv_pixel(width, height);
    }
}

/// The second size is converted in bands on several threads.
fn converts_like_yuv_pixel(width: u32, height: u32) {
    let (cw, ch) = crate::format::chroma_size(width, height);
    let mut seed = 0x9e37_79b9_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 24) as u8
    };
    let luma: Vec<u8> = (0..width * height).map(|_| next()).collect();
    let u: Vec<u8> = (0..cw * ch).map(|_| next()).collect();
    let v: Vec<u8> = (0..cw * ch).map(|_| next()).collect();
    let i420 = [luma.as_slice(), &u, &v].concat();
    let uv: Vec<u8> = u.iter().zip(&v).flat_map(|(&u, &v)| [u, v]).collect();
    let nv12 = [luma.as_slice(), &uv].concat();
    for matrix in [
        ColorMatrix::Bt601Full,
        ColorMatrix::Bt601Limited,
        ColorMatrix::Bt709Limited,
    ] {
        let c = matrix.coefficients();
        for frame in [
            VideoFrame::i420(width, height, i420.clone()).unwrap(),
            VideoFrame::nv12(width, height, nv12.clone()).unwrap(),
        ] {
            let rgba = frame.with_matrix(matrix).rgba8().to_vec();
            for (at, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (at as u32 % width, at as u32 / width);
                let chroma = ((y / 2) * cw + x / 2) as usize;
                assert_eq!(
                    *pixel,
                    yuv_pixel(&c, luma[at], u[chroma], v[chroma]),
                    "{matrix:?} {x},{y}"
                );
            }
        }
    }
}

#[test]
fn a_frame_scaled_by_nearest_pixels_has_the_pixels_of_its_whole_conversion() {
    let (width, height) = (17_u32, 9_u32);
    let (cw, ch) = crate::format::chroma_size(width, height);
    let bytes = |count: u32, salt: u32| (0..count).map(move |at| (at.wrapping_mul(2_654_435_761) ^ salt) as u8);
    let luma: Vec<u8> = bytes(width * height, 7).collect();
    let (u, v): (Vec<u8>, Vec<u8>) = (bytes(cw * ch, 3).collect(), bytes(cw * ch, 11).collect());
    let uv: Vec<u8> = u.iter().zip(&v).flat_map(|(&u, &v)| [u, v]).collect();
    let rgba: Vec<u8> = bytes(width * height * 4, 5).collect();
    let frames = [
        VideoFrame::i420(width, height, [luma.as_slice(), &u, &v].concat()).unwrap(),
        VideoFrame::nv12(width, height, [luma.as_slice(), &uv].concat())
            .unwrap()
            .with_matrix(ColorMatrix::Bt709Limited),
        VideoFrame::rgba(width, height, rgba).unwrap(),
    ];
    for frame in frames {
        for (w, h) in [(5_u32, 3_u32), (17, 9), (40, 20), (1, 1), (16, 2), (600, 500)] {
            let mut scaled = vec![0_u8; (w * h * 4) as usize];
            frame.nearest_into((w, h), &mut scaled);
            let whole = frame.rgba8();
            let centre = |at: u32, count: u32, side: u32| ((2 * at + 1) * side / (2 * count)).min(side - 1);
            for (at, pixel) in scaled.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (at as u32 % w, at as u32 / w);
                let from = (centre(y, h, height) * width + centre(x, w, width)) as usize * 4;
                assert_eq!(
                    pixel.as_slice(),
                    &whole[from..from + 4],
                    "{:?} {w}x{h} at {x},{y}",
                    frame.format()
                );
            }
        }
    }
}

#[test]
fn the_red_and_blue_tables_equal_yuv_pixel_for_every_luma_and_chroma() {
    for matrix in [
        ColorMatrix::Bt601Full,
        ColorMatrix::Bt601Limited,
        ColorMatrix::Bt709Limited,
    ] {
        let c = matrix.coefficients();
        let tables = Tables::new(&c);
        for y in 0..=u8::MAX {
            for chroma in 0..=u8::MAX {
                let (row, column) = (usize::from(chroma), usize::from(y));
                assert_eq!(tables.red[row][column], yuv_pixel(&c, y, 0, chroma)[0]);
                assert_eq!(tables.blue[row][column], yuv_pixel(&c, y, chroma, 0)[2]);
            }
        }
    }
}

/// A frame of `format` from full-size U and V, each chroma sample taken from the top left pixel of its block, and
/// the same frame with every plane padded and placed backwards in one buffer.
fn frames_of(format: PixelFormat, (width, height): (u32, u32), [y, u, v]: [&[u8]; 3]) -> (VideoFrame, VideoFrame) {
    let (across, down) = format.subsampling();
    let (cw, ch) = format.plane_size(1, width, height);
    let block = |plane: &[u8]| -> Vec<u8> {
        (0..ch)
            .flat_map(|row| (0..cw).map(move |column| (row * down * width + column * across) as usize))
            .map(|at| plane[at])
            .collect()
    };
    let planes: Vec<Vec<u8>> = match format.chroma() {
        Chroma::None => vec![y.to_vec()],
        Chroma::Interleaved => vec![
            y.to_vec(),
            block(u).iter().zip(block(v)).flat_map(|(&u, v)| [u, v]).collect(),
        ],
        Chroma::Planar => vec![y.to_vec(), block(u), block(v)],
    };
    let packed = VideoFrame::new(format, width, height, planes.concat()).unwrap();
    let mut buffer = vec![0xa5_u8; 7];
    let mut layout = vec![PlaneLayout::default(); planes.len()];
    for (index, plane) in planes.iter().enumerate().rev() {
        let row = format.row_bytes(index, width);
        let stride = row + 2 * format.texel_bytes(index) + 4;
        layout[index] = PlaneLayout {
            offset: buffer.len(),
            stride,
        };
        for line in plane.chunks(row) {
            buffer.extend_from_slice(line);
            buffer.resize(buffer.len() + stride - row, 0x5a);
        }
    }
    let shared: std::sync::Arc<dyn crate::FrameBuffer> = std::sync::Arc::new(buffer);
    let strided = VideoFrame::from_planes(format, (width, height), shared, &layout).unwrap();
    (packed, strided)
}

#[test]
fn every_format_converts_like_yuv_pixel_with_the_chroma_of_its_block_packed_or_strided() {
    let (width, height) = (37_u32, 11_u32);
    let mut seed = 0x1234_5678_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 24) as u8
    };
    let [y, u, v]: [Vec<u8>; 3] = std::array::from_fn(|_| (0..width * height).map(|_| next()).collect());
    for format in [
        PixelFormat::Gray8,
        PixelFormat::Nv12,
        PixelFormat::Nv16,
        PixelFormat::I420,
        PixelFormat::I422,
        PixelFormat::I444,
    ] {
        let (across, down) = format.subsampling();
        for matrix in [
            ColorMatrix::Bt601Full,
            ColorMatrix::Bt709Full,
            ColorMatrix::Bt709Limited,
        ] {
            let c = matrix.coefficients();
            let (packed, strided) = frames_of(format, (width, height), [&y, &u, &v]);
            let (packed, strided) = (packed.with_matrix(matrix), strided.with_matrix(matrix));
            assert_eq!(packed, strided, "{format:?}");
            assert_eq!(packed.rgba8(), strided.rgba8(), "{format:?}");
            for frame in [&packed, &strided] {
                let lanes = convert(frame, rows_in_lanes);
                assert_eq!(lanes, convert(frame, rows_by_tables), "{format:?} {matrix:?}");
                assert_eq!(lanes, frame.rgba8(), "{format:?} {matrix:?}");
            }
            for (at, pixel) in packed.rgba8().as_chunks::<4>().0.iter().enumerate() {
                let (x, row) = (at as u32 % width, at as u32 / width);
                let block = ((row / down * down) * width + x / across * across) as usize;
                let (cu, cv) = if format == PixelFormat::Gray8 {
                    (128, 128)
                } else {
                    (u[block], v[block])
                };
                assert_eq!(*pixel, yuv_pixel(&c, y[at], cu, cv), "{format:?} {matrix:?} {x},{row}");
            }
            let mut scaled = vec![0_u8; 13 * 5 * 4];
            let mut scaled_strided = scaled.clone();
            packed.nearest_into((13, 5), &mut scaled);
            strided.nearest_into((13, 5), &mut scaled_strided);
            assert_eq!(scaled, scaled_strided, "{format:?}");
        }
    }
}

#[test]
fn a_strided_rgba_frame_gives_its_rows_without_the_padding() {
    let rows = [
        [1_u8, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0],
        [9, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0],
    ]
    .concat();
    let shared: std::sync::Arc<dyn crate::FrameBuffer> = std::sync::Arc::new(rows);
    let layout = [PlaneLayout { offset: 0, stride: 12 }];
    let frame = VideoFrame::from_planes(PixelFormat::Rgba8, (2, 2), shared, &layout).unwrap();
    assert_eq!(frame.rgba8(), (1..=16).collect::<Vec<u8>>());
}
