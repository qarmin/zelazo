//! Frames shown turned and mirrored.

use zelazo_video::{Orientation, Rotation, VideoFrame};

const ROTATIONS: [Rotation; 4] = [
    Rotation::Upright,
    Rotation::Clockwise90,
    Rotation::Clockwise180,
    Rotation::Clockwise270,
];

/// A 3x2 picture whose pixels are A B C over D E F, each pixel's red its letter.
fn letters() -> VideoFrame {
    let rgba = b"ABCDEF".iter().flat_map(|&letter| [letter, 0, 0, 255]).collect();
    VideoFrame::rgba(3, 2, rgba).expect("RGBA")
}

fn shown(frame: &VideoFrame) -> String {
    frame
        .rgba8()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| char::from(pixel[0]))
        .collect()
}

#[test]
fn each_orientation_shows_the_picture_as_exif_names_it() {
    let expected = [
        (Orientation::UPRIGHT, (3, 2), "ABCDEF"),
        (Orientation::turned(Rotation::Clockwise90), (2, 3), "DAEBFC"),
        (Orientation::turned(Rotation::Clockwise180), (3, 2), "FEDCBA"),
        (Orientation::turned(Rotation::Clockwise270), (2, 3), "CFBEAD"),
        (Orientation::UPRIGHT.mirrored(), (3, 2), "CBAFED"),
        (Orientation::turned(Rotation::Clockwise90).mirrored(), (2, 3), "FCEBDA"),
        (Orientation::turned(Rotation::Clockwise180).mirrored(), (3, 2), "DEFABC"),
        (Orientation::turned(Rotation::Clockwise270).mirrored(), (2, 3), "ADBECF"),
    ];
    for (orientation, size, pixels) in expected {
        let frame = letters().with_orientation(orientation);
        assert_eq!(frame.displayed_size(), size, "{orientation:?}");
        assert_eq!((frame.width(), frame.height()), (3, 2), "the stored size stays");
        assert_eq!(shown(&frame), pixels, "{orientation:?}");
    }
}

#[test]
fn a_turned_yuv_frame_shows_its_upright_conversion_turned_and_nearest_reads_the_shown_picture() {
    let (width, height) = (6, 4);
    let nv12: Vec<u8> = (0..width * height + width * height / 2)
        .map(|at| (at * 37 % 251) as u8)
        .collect();
    let upright = VideoFrame::nv12(width, height, nv12.clone()).expect("NV12");
    for rotation in ROTATIONS {
        for mirrored in [false, true] {
            let orientation = Orientation { rotation, mirrored };
            let turned = VideoFrame::nv12(width, height, nv12.clone())
                .expect("NV12")
                .with_orientation(orientation);
            assert_eq!(
                turned.rgba8(),
                orientation.apply(upright.rgba8(), (width, height)),
                "{orientation:?}"
            );
            let size = turned.displayed_size();
            let mut nearest = vec![0; size.0 as usize * size.1 as usize * 4];
            turned.nearest_into(size, &mut nearest);
            assert_eq!(
                nearest,
                turned.rgba8(),
                "{orientation:?}: nearest at the shown size is the picture"
            );
        }
    }
}

#[test]
fn the_source_map_names_the_stored_pixel_of_every_shown_one() {
    let size = (5, 3);
    for rotation in ROTATIONS {
        for mirrored in [false, true] {
            let orientation = Orientation { rotation, mirrored };
            let map = orientation.source_map(size);
            let (shown_width, shown_height) = orientation.displayed(size);
            let mut seen = [false; 15];
            for y in 0..shown_height as i32 {
                for x in 0..shown_width as i32 {
                    let (sx, sy) = map.source((x, y));
                    assert!((0..5).contains(&sx) && (0..3).contains(&sy), "{orientation:?}");
                    seen[(sy * 5 + sx) as usize] = true;
                }
            }
            assert!(
                seen.iter().all(|&seen| seen),
                "{orientation:?}: every stored pixel shown once"
            );
        }
    }
}

#[test]
fn apply_reads_every_shown_pixel_where_the_source_map_says() {
    let size = (5, 3);
    let stored: Vec<u8> = (0..5 * 3 * 4).map(|at| at as u8).collect();
    for rotation in ROTATIONS {
        for mirrored in [false, true] {
            let orientation = Orientation { rotation, mirrored };
            let map = orientation.source_map(size);
            let (shown_width, shown_height) = orientation.displayed(size);
            let expected: Vec<u8> = (0..shown_height as i32)
                .flat_map(|y| (0..shown_width as i32).map(move |x| (x, y)))
                .flat_map(|at| {
                    let (sx, sy) = map.source(at);
                    let from = (sy * 5 + sx) as usize * 4;
                    stored[from..from + 4].to_vec()
                })
                .collect();
            assert_eq!(orientation.apply(&stored, size), expected, "{orientation:?}");
        }
    }
    assert_eq!(
        Orientation::turned(Rotation::Clockwise90).apply(&[1; 7], (1, 2)),
        vec![0; 7]
    );
}
