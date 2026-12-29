use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use zelazo_video::{ColorMatrix, PixelFormat, Showing, VideoError, VideoFrame, Videos, byte_len};

/// A 3x3 frame: odd sizes have a chroma plane rounded up, the classic place for an off-by-one.
fn i420_3x3() -> VideoFrame {
    let y = [16, 128, 235, 16, 128, 235, 16, 128, 235];
    let (u, v) = ([90, 128, 128, 200], [240, 128, 128, 60]);
    VideoFrame::i420(3, 3, [&y[..], &u, &v].concat()).expect("a 3x3 frame")
}

#[test]
fn sizes_and_lengths_are_checked_with_chroma_rounded_up() {
    assert_eq!(byte_len(PixelFormat::Nv12, 3, 3), 9 + 2 * 4);
    assert_eq!(byte_len(PixelFormat::I420, 4, 2), 8 + 2 * 2);
    assert_eq!(
        VideoFrame::nv12(3, 3, vec![0; 16]),
        Err(VideoError::BadLength {
            format: PixelFormat::Nv12,
            width: 3,
            height: 3,
            expected: 17,
            actual: 16
        })
    );
    assert_eq!(
        VideoFrame::rgba(0, 4, Vec::new()),
        Err(VideoError::BadSize { width: 0, height: 4 })
    );
    assert_eq!(
        i420_3x3().planes().iter().map(|p| p.data().len()).collect::<Vec<_>>(),
        [9, 4, 4]
    );
}

#[test]
fn nv12_and_i420_of_the_same_picture_convert_to_the_same_rgba() {
    let i420 = i420_3x3().with_matrix(ColorMatrix::Bt709Limited);
    let planes = i420.planes();
    let interleaved: Vec<u8> = planes[1]
        .data()
        .iter()
        .zip(planes[2].data())
        .flat_map(|(&u, &v)| [u, v])
        .collect();
    let nv12 = VideoFrame::nv12(3, 3, [planes[0].data(), &interleaved].concat())
        .unwrap()
        .with_matrix(ColorMatrix::Bt709Limited);
    assert_eq!(nv12.rgba8(), i420.rgba8());
    let rgba = i420.rgba8();
    assert_eq!(rgba.len(), 3 * 3 * 4);
    assert_eq!(&rgba[4..8], &[255, 79, 50, 255], "top middle: the first chroma sample");
    assert_eq!(
        &rgba[32..36],
        &[133, 255, 255, 255],
        "bottom right: alone with the 4th chroma sample"
    );
}

#[test]
fn a_rgba_frame_is_its_own_rgba() {
    let frame = VideoFrame::rgba(1, 1, vec![1, 2, 3, 4]).unwrap();
    assert_eq!(frame.rgba8(), [1, 2, 3, 4]);
}

#[test]
fn publishing_keeps_the_newest_frame_counts_skipped_ones_and_wakes_once_per_batch() {
    let videos = Videos::new();
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&wakes);
    videos.set_waker(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let window = videos.viewer();
    let camera = videos.source("camera");
    let frame = |value: u8| VideoFrame::rgba(1, 1, vec![value, 0, 0, 255]).unwrap();
    assert_eq!(camera.push(frame(1)), 1);
    assert_eq!(camera.push(frame(2)), 2);
    videos.publish("other", frame(9));
    assert_eq!(wakes.load(Ordering::SeqCst), 1, "the consumer has not looked yet");
    assert_eq!(videos.latest("camera").unwrap().rgba8()[0], 2);
    assert_eq!(videos.latest("camera").unwrap().sequence(), 2);
    assert_eq!(camera.latest().unwrap().sequence(), 2);
    assert_eq!(window.take_changed(), ["camera", "other"]);
    assert!(!window.has_changes());
    camera.push(frame(3));
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    let stats = videos.stats()["camera"];
    assert_eq!((stats.published, stats.replaced_unseen, stats.last_sequence), (3, 1, 3));

    window.take_changed();
    videos.remove("camera");
    assert!(videos.latest("camera").is_none());
    assert_eq!(window.take_changed(), ["camera"], "removal changes what is shown");
}

#[test]
fn a_stream_that_comes_or_ends_while_the_window_is_idle_wakes_it_and_frees_a_decoder_waiting_for_the_take() {
    let videos = Videos::new();
    let window = videos.viewer();
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&wakes);
    videos.set_waker(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let camera = videos.source("camera");
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        1,
        "the missing picture becomes a camera warming up"
    );
    assert_eq!(window.take_changed(), ["camera"]);
    drop(videos.source("camera"));
    assert!(!window.has_changes(), "announced again: nothing to draw anew");
    camera.push(VideoFrame::rgba(1, 1, vec![0; 4]).unwrap());
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    let waiter = {
        let camera = camera;
        std::thread::spawn(move || camera.wait_while_unseen(Duration::from_secs(10)))
    };
    std::thread::sleep(Duration::from_millis(20));
    let started = Instant::now();
    videos.remove("camera");
    assert!(waiter.join().unwrap());
    assert!(started.elapsed() < Duration::from_secs(5), "woken, not timed out");
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        2,
        "the window had not taken the last frame yet"
    );
    assert_eq!(window.take_changed(), ["camera"]);
    videos.remove("camera");
    assert!(!window.has_changes(), "nothing left to remove");
    videos.source("camera");
    assert_eq!(window.take_changed(), ["camera"]);
    videos.remove("camera");
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        4,
        "the camera warming up is a missing picture again"
    );
    assert_eq!(window.take_changed(), ["camera"]);
}

#[test]
fn a_waker_set_while_changes_wait_is_called_at_once() {
    let videos = Videos::new();
    let _window = videos.viewer();
    videos.publish("early", VideoFrame::rgba(1, 1, vec![0; 4]).expect("a frame"));
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&wakes);
    videos.set_waker(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
}

#[test]
fn a_decoder_waiting_on_a_hidden_stream_wakes_when_the_window_shows_it() {
    let videos = Videos::new();
    let source = videos.source("camera");
    assert_eq!(
        source.wait_while_hidden(Duration::from_secs(5)),
        Showing::Unknown,
        "no window: no wait"
    );
    let window = videos.viewer();
    assert_eq!(source.showing(), Showing::Unknown, "a window that has not drawn yet");
    window.set_showing(BTreeMap::new());
    assert_eq!(source.wait_while_hidden(Duration::from_millis(5)), Showing::Hidden);
    let shown = Showing::Visible {
        width: 320,
        height: 180,
    };
    let waiting = std::thread::spawn(move || source.wait_while_hidden(Duration::MAX));
    std::thread::sleep(Duration::from_millis(20));
    window.set_showing(BTreeMap::from([("camera".to_owned(), shown)]));
    assert_eq!(waiting.join().unwrap(), shown);
    assert_eq!(Showing::Hidden.larger(shown), shown);
    assert_eq!(
        shown.larger(Showing::Visible {
            width: 100,
            height: 100
        }),
        shown
    );
}

#[test]
fn a_decoder_waiting_for_a_new_size_wakes_when_the_window_draws_the_stream_otherwise() {
    let videos = Videos::new();
    let source = videos.source("camera");
    let window = videos.viewer();
    let small = Showing::Visible { width: 160, height: 90 };
    window.set_showing(BTreeMap::from([("camera".to_owned(), small)]));
    assert_eq!(
        source.wait_while_showing(small, Duration::from_millis(5)),
        small,
        "timed out"
    );
    let waiting = std::thread::spawn(move || source.wait_while_showing(small, Duration::from_secs(5)));
    std::thread::sleep(Duration::from_millis(20));
    let other = Showing::Visible { width: 1, height: 1 };
    window.set_showing(BTreeMap::from([
        ("camera".to_owned(), small),
        ("other".to_owned(), other),
    ]));
    std::thread::sleep(Duration::from_millis(20));
    assert!(!waiting.is_finished(), "another stream changed, not this one");
    let large = Showing::Visible {
        width: 640,
        height: 360,
    };
    window.set_showing(BTreeMap::from([("camera".to_owned(), large)]));
    assert_eq!(waiting.join().unwrap(), large);
}

#[test]
fn a_decoder_waiting_on_an_unseen_frame_wakes_when_the_window_takes_it() {
    let videos = Videos::new();
    let source = videos.source("camera");
    assert!(
        source.wait_while_unseen(Duration::from_secs(5)),
        "nothing published: nothing to wait for"
    );
    let window = videos.viewer();
    source.push(VideoFrame::rgba(1, 1, vec![0; 4]).expect("a frame"));
    assert!(!source.wait_while_unseen(Duration::from_millis(5)));
    let waiting = std::thread::spawn(move || source.wait_while_unseen(Duration::from_secs(5)));
    std::thread::sleep(Duration::from_millis(20));
    assert!(!waiting.is_finished());
    assert_eq!(window.take_changed(), ["camera"]);
    assert!(waiting.join().unwrap());
}

#[test]
fn a_frame_is_presented_when_the_window_says_so_after_taking_it_and_waiters_wake_then() {
    let videos = Videos::new();
    let window = videos.viewer();
    let source = videos.source("camera");
    let sequence = source.push(VideoFrame::rgba(1, 1, vec![0; 4]).expect("a frame"));
    window.mark_presented();
    assert_eq!(source.presented(), None, "not taken yet");
    assert_eq!(source.wait_presented(sequence, Duration::from_millis(5)), None);
    let waiting = {
        let source = source.clone();
        std::thread::spawn(move || source.wait_presented(sequence, Duration::from_secs(5)))
    };
    assert_eq!(window.take_changed(), ["camera"]);
    std::thread::sleep(Duration::from_millis(20));
    assert!(!waiting.is_finished(), "taken is not presented");
    let before = Instant::now();
    window.mark_presented();
    let presented = waiting.join().unwrap().expect("presented");
    assert_eq!(presented.sequence, sequence);
    assert!(presented.at >= before);
    assert_eq!(videos.stats()["camera"].presented, 1);

    source.push(VideoFrame::rgba(1, 1, vec![0; 4]).expect("a frame"));
    window.set_showing(BTreeMap::new());
    window.take_changed();
    window.mark_presented();
    assert_eq!(source.presented(), Some(presented), "a hidden stream is not on screen");
}

#[test]
fn several_windows_on_one_hub_want_what_any_of_them_shows_and_each_takes_its_own_frames() {
    let videos = Videos::new();
    let (main, popout) = (videos.viewer(), videos.viewer());
    let source = videos.source("camera");
    let visible = |width, height| Showing::Visible { width, height };
    let shows = |window: &zelazo_video::Viewer, shown: Option<Showing>| {
        window.set_showing(shown.map(|shown| ("camera".to_owned(), shown)).into_iter().collect());
    };
    shows(&main, None);
    assert_eq!(source.showing(), Showing::Unknown, "the other window has not drawn yet");
    shows(&popout, Some(visible(1920, 1080)));
    shows(&main, Some(visible(320, 180)));
    assert_eq!(
        source.showing(),
        visible(1920, 1080),
        "the largest wins whichever window drew last"
    );
    shows(&popout, None);
    assert_eq!(source.showing(), visible(320, 180));
    shows(&main, None);
    assert_eq!(source.showing(), Showing::Hidden);

    shows(&main, Some(visible(320, 180)));
    let sequence = source.push(VideoFrame::rgba(1, 1, vec![0; 4]).expect("a frame"));
    assert!(
        main.has_changes() && popout.has_changes(),
        "every window draws the new frame"
    );
    assert_eq!(popout.take_changed(), ["camera"]);
    assert!(source.unseen(), "the window that shows it has not taken it");
    let waiting = {
        let source = source.clone();
        std::thread::spawn(move || source.wait_while_unseen(Duration::from_secs(5)))
    };
    std::thread::sleep(Duration::from_millis(20));
    assert!(!waiting.is_finished());
    assert_eq!(main.take_changed(), ["camera"]);
    assert!(waiting.join().unwrap());
    popout.mark_presented();
    assert_eq!(source.presented(), None, "hidden in the window that presented");
    main.mark_presented();
    assert_eq!(source.presented().map(|shown| shown.sequence), Some(sequence));

    source.push(VideoFrame::rgba(1, 1, vec![0; 4]).expect("a frame"));
    assert!(source.unseen());
    shows(&main, None);
    assert!(!source.unseen(), "no window that shows it waits for it");
    shows(&main, Some(visible(320, 180)));
    drop(main);
    assert!(!source.unseen(), "a closed window waits for nothing");
    assert_eq!(source.showing(), Showing::Hidden, "the window left hides it");
}

#[test]
fn a_scaling_decoder_keeps_the_shape_of_its_picture_and_settles_on_one_size() {
    let own = (1280, 720);
    let visible = |width, height| Showing::Visible { width, height };
    assert_eq!(visible(640, 500).decoded_size(own), Some((640, 360)));
    assert_eq!(visible(2000, 360).decoded_size(own), Some((640, 360)));
    assert_eq!(visible(2000, 1000).decoded_size(own), Some(own), "never enlarged");
    assert_eq!(Showing::Hidden.decoded_size(own), None);
    assert_eq!(Showing::Unknown.decoded_size(own), None);
    for (width, height) in (1..1300).step_by(7).flat_map(|w| [(w, 300), (w, 719), (w, 1)]) {
        let size = visible(width, height).decoded_size(own).unwrap();
        assert!(size.0 <= width && size.1 <= height, "{width}x{height}: {size:?}");
        let drawn = visible(size.0, size.1);
        assert_eq!(drawn.decoded_size(own), Some(size), "{width}x{height}");
    }
}
