//! Random input (`Harness::monkey`), with a new frame of a camera now and then.

use zelazo_example_camera_wall::cameras::{encode, picture, source};
use zelazo_example_camera_wall::decoder::MjpegDecoder;
use zelazo_example_camera_wall::{MAX_CAMERAS, Wall, still_videos};
use zelazo_test::Harness;

const SMALL: (u32, u32) = (64, 36);

#[test]
fn random_input_never_gives_a_frame_that_differs_from_one_made_from_scratch() {
    for seed in 1..=3_u64 {
        let videos = still_videos(MAX_CAMERAS, SMALL).unwrap();
        let mut h = Harness::new(Wall::new(4, SMALL)).size(640, 400).videos(videos.clone());
        for round in 0..10_usize {
            assert_eq!(h.monkey(seed * 100 + round as u64, 30), Ok(()), "round {round}");
            let jpeg = encode(&picture(SMALL.0, SMALL.1, round), SMALL.0, SMALL.1).unwrap();
            videos.publish(&source(round % MAX_CAMERAS), MjpegDecoder::new().decode(&jpeg).unwrap());
            h.take_video_frames().unwrap();
            h.assert_clean();
        }
    }
}
