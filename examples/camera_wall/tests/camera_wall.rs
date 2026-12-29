use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use zelazo_example_camera_wall::{
    MAX_CAMERAS, Wall,
    cameras::{Cameras, Feed, encode, encode_loop, picture, source},
    decoder::{MjpegDecoder, MjpegOutput},
    grid, run, still_videos,
};
use zelazo_test::{DamageKind, DesignRules, Harness};
use zelazo_video::{Orientation, Rotation, Showing, Videos};

const SMALL: (u32, u32) = (64, 36);

fn tiles(harness: &mut Harness<Wall>) -> usize {
    harness
        .tree()
        .expect("a tree")
        .nodes
        .iter()
        .filter(|node| node.key.as_str().starts_with("tile-"))
        .count()
}

#[test]
fn the_grid_is_as_square_as_the_count_allows() {
    assert_eq!([1, 2, 4, 5, 9].map(grid), [(1, 1), (2, 1), (2, 2), (3, 2), (3, 3)]);
}

#[test]
fn every_shown_camera_has_a_tile_with_pixels_and_a_new_frame_repaints_only_its_tile() {
    let videos = still_videos(MAX_CAMERAS, SMALL).unwrap();
    let mut harness = Harness::new(Wall::new(4, SMALL)).size(640, 400).videos(videos.clone());
    assert_eq!(tiles(&mut harness), 4);
    harness.assert_clean();
    harness.click("show-9").unwrap();
    assert_eq!(tiles(&mut harness), 9);
    harness.assert_clean();

    harness.take_video_frames().unwrap();
    harness.take_damage().unwrap();
    let jpeg = encode(&picture(SMALL.0, SMALL.1, 7), SMALL.0, SMALL.1).unwrap();
    videos.publish(&source(2), MjpegDecoder::new().decode(&jpeg).unwrap());
    assert_eq!(harness.take_video_frames().unwrap(), 1);
    let tile = harness.rect("tile-2").unwrap();
    assert_eq!(harness.take_damage().unwrap(), (DamageKind::Regions, vec![tile]));
    harness.assert_clean();
}

#[test]
fn camera_threads_publish_only_for_shown_cameras_and_stop_when_dropped() {
    let videos = Videos::new();
    let frames = encode_loop(SMALL.0, SMALL.1).unwrap();
    let feed = Feed {
        fps: 200.0,
        output: MjpegOutput::I420,
        orientation: Orientation::turned(Rotation::Clockwise90).mirrored(),
        decode_all: false,
        full_frames: false,
    };
    let shown = Showing::Visible {
        width: 320,
        height: 180,
    };
    let window = videos.viewer();
    window.set_showing(BTreeMap::from([(source(0), shown), (source(1), shown)]));
    let cameras = Cameras::start(&videos, &frames, 3, feed);
    // Generous: under qemu every decode is slow, and the two cameras start in no particular order.
    let deadline = Instant::now() + Duration::from_secs(60);
    let both = |videos: &Videos| videos.latest(&source(0)).is_some() && videos.latest(&source(1)).is_some();
    while !both(&videos) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(videos.latest(&source(0)).is_some() && videos.latest(&source(1)).is_some());
    assert!(videos.latest(&source(2)).is_none(), "the third camera is not shown");
    let frame = videos.latest(&source(0)).unwrap();
    assert_eq!(frame.orientation(), feed.orientation);
    assert_eq!(
        frame.displayed_size(),
        (SMALL.1, SMALL.0),
        "shown turned, its planes as decoded"
    );
    let first = videos.stats()[&source(0)].published;
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        videos.stats()[&source(0)].published,
        first,
        "no window took the frame, so none was decoded after it"
    );
    assert!(cameras.stats().skipped_unseen > 0);
    let report = videos.producer(&source(0)).expect("every camera reports what it did");
    assert!(
        report.made >= 1 && report.failed == 0 && report.received >= report.made + report.skipped,
        "{report:?}"
    );
    window.take_changed();
    let deadline = Instant::now() + Duration::from_secs(60);
    while videos.stats()[&source(0)].published == first && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        videos.stats()[&source(0)].replaced_unseen,
        0,
        "every decoded frame reached the window"
    );
    drop(cameras);
    let published = videos.stats();
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(videos.stats(), published, "nothing arrives after the cameras stopped");
}

#[test]
fn the_command_line_writes_a_picture_and_rejects_nonsense() {
    let dir = std::env::temp_dir().join(format!("zelazo-camera-wall-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("wall.png");
    let args = ["--png", path.to_str().unwrap(), "--res", "360", "--cameras", "4"].map(String::from);
    assert!(run(args).unwrap().starts_with("wrote"));
    assert!(std::fs::metadata(&path).unwrap().len() > 1000);
    std::fs::remove_dir_all(&dir).unwrap();
    run(["--res".to_owned(), "8k".to_owned()]).unwrap_err();
    run(["--turn".to_owned(), "45".to_owned()]).unwrap_err();
    let bench = run(["--decode-bench", "--res", "360", "--frames", "2"].map(String::from)).unwrap();
    assert!(bench.contains("ms per frame"), "{bench}");
}

#[test]
fn the_buttons_take_another_row_in_a_narrow_window() {
    let videos = still_videos(MAX_CAMERAS, SMALL).unwrap();
    let mut harness = Harness::new(Wall::new(4, SMALL)).size(288, 384).videos(videos);
    harness.assert_clean();
    assert!(harness.rect("show-9").unwrap().y > harness.rect("show-1").unwrap().y);
}

#[test]
fn a_camera_keeps_its_shape_in_a_window_of_any_size() {
    let videos = still_videos(MAX_CAMERAS, SMALL).unwrap();
    for (width, height) in [(1280, 720), (900, 900), (1400, 500)] {
        let mut harness = Harness::new(Wall::new(4, SMALL))
            .size(width, height)
            .videos(videos.clone());
        let lints = harness.design_lints(&DesignRules::desktop()).unwrap();
        let faults: Vec<String> = lints.iter().map(ToString::to_string).collect();
        assert!(faults.is_empty(), "{width}x{height}: {faults:?}");
    }
}
