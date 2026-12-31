//! Live video: a new frame of a stream repaints only where the stream is shown, without building the view again.

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Code, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Size, Style};
use zelazo_layout::Rect;
use zelazo_scene::{Assets, Rgba8Image};
use zelazo_test::{DamageKind, Harness, Raster};
use zelazo_video::{ProducerReport, Showing, VideoFrame, Videos};

const WINDOW: (u32, u32) = (200, 150);

#[derive(Default)]
struct Wall {
    builds: Cell<usize>,
}

fn sized(element: Element<()>, width: f32, height: f32) -> Element<()> {
    element.layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

impl App for Wall {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        self.builds.set(self.builds.get() + 1);
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                overflow_x: Overflow::Clip,
                padding: Edges::all(10.0),
                gap: 10.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.background".into()),
                ..Style::default()
            })
            .child(sized(Element::video("left", "left"), 60.0, 40.0))
            .child(sized(Element::video("right", "right"), 200.0, 40.0))
    }
}

fn grey(value: u8) -> VideoFrame {
    let (width, height) = (8, 6);
    let chroma = 4 * 3;
    VideoFrame::i420(width, height, [vec![value; 48], vec![128; 2 * chroma]].concat()).expect("an I420 frame")
}

fn wall(raster: Raster) -> (Harness<Wall>, Videos) {
    let videos = Videos::new();
    videos.publish("left", grey(40));
    videos.publish("right", grey(200));
    let mut harness = Harness::new(Wall::default())
        .size(WINDOW.0, WINDOW.1)
        .videos(videos.clone());
    harness.set_raster(raster);
    (harness, videos)
}

#[test]
fn a_new_frame_damages_only_its_own_rectangle_and_the_view_is_not_built_again() {
    let (mut harness, videos) = wall(Raster::Checked);
    harness.frame().unwrap();
    assert_eq!(
        harness.take_video_frames().unwrap(),
        2,
        "published before the start, still taken once"
    );
    harness.take_damage().unwrap();
    assert_eq!(harness.take_video_frames().unwrap(), 0);
    let builds = harness.app().builds.get();
    assert!(!harness.needs_frame());

    videos.publish("left", grey(90));
    assert!(!harness.needs_frame(), "nobody has looked at the hub yet");
    assert_eq!(harness.take_video_frames().unwrap(), 1);
    assert!(harness.needs_frame(), "the window has to show the new frame");
    assert_eq!(
        harness.take_damage().unwrap(),
        (DamageKind::Regions, vec![Rect::new(10.0, 10.0, 60.0, 40.0)])
    );
    assert_eq!(harness.app().builds.get(), builds);
    let frame = harness.frame().unwrap();
    assert_eq!(frame.pixel(40, 30), Some([90, 90, 90, 255]));
    let stats = harness.stats().unwrap();
    assert_eq!(
        (stats.damage, stats.damage_regions, stats.warnings),
        (DamageKind::Regions, 1, 0)
    );
    harness.assert_clean();
}

#[test]
fn a_clipped_video_damages_only_what_is_visible() {
    let (mut harness, videos) = wall(Raster::Incremental);
    harness.take_video_frames().unwrap();
    harness.take_damage().unwrap();
    videos.publish("right", grey(10));
    videos.publish("left", grey(20));
    assert_eq!(harness.take_video_frames().unwrap(), 2);
    let (_, regions) = harness.take_damage().unwrap();
    assert_eq!(
        regions,
        [Rect::new(10.0, 10.0, 60.0, 40.0), Rect::new(80.0, 10.0, 120.0, 40.0)]
    );
    let frame = harness.frame().unwrap();
    assert_eq!(frame.pixel(150, 30), Some([10, 10, 10, 255]), "repainted in place");
    assert_eq!(frame.pixel(30, 30), Some([20, 20, 20, 255]));
}

#[test]
fn an_ended_stream_shows_the_placeholder_and_a_returning_one_clears_it() {
    let (mut harness, videos) = wall(Raster::OnDemand);
    harness.frame().unwrap();
    videos.remove("left");
    harness.take_video_frames().unwrap();
    assert!(harness.diagnostics().unwrap().has(Code::MissingAsset));
    assert_ne!(harness.frame().unwrap().pixel(40, 30), Some([40, 40, 40, 255]));

    videos.publish("left", grey(40));
    harness.take_video_frames().unwrap();
    assert!(!harness.diagnostics().unwrap().has(Code::MissingAsset));
    assert_eq!(harness.frame().unwrap().pixel(40, 30), Some([40, 40, 40, 255]));
}

#[test]
fn an_announced_stream_draws_nothing_until_its_first_frame() {
    let videos = Videos::new();
    let camera = videos.source("left");
    videos.publish("right", grey(200));
    let mut harness = Harness::new(Wall::default())
        .size(WINDOW.0, WINDOW.1)
        .videos(videos.clone());
    let background = harness.frame().unwrap().pixel(5, 5);
    assert!(
        !harness.diagnostics().unwrap().has(Code::MissingAsset),
        "a camera warming up is no error"
    );
    assert_eq!(
        harness.frame().unwrap().pixel(40, 30),
        background,
        "no placeholder over it"
    );

    camera.push(grey(40));
    harness.take_video_frames().unwrap();
    assert_eq!(harness.frame().unwrap().pixel(40, 30), Some([40, 40, 40, 255]));

    videos.remove("left");
    harness.take_video_frames().unwrap();
    assert!(
        harness.diagnostics().unwrap().has(Code::MissingAsset),
        "an ended stream is missing again"
    );
}

/// A 4:3 frame in a 2:1 box: covering cuts its top and bottom, containing leaves bars at the sides.
#[test]
fn a_frame_of_another_shape_is_cropped_to_cover_or_fitted_whole() {
    struct Fitted(zelazo_ir::MediaFit);
    impl App for Fitted {
        type Msg = ();
        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }
        fn view(&self, _: &ViewCx) -> Element<()> {
            Element::container("root")
                .style(Style {
                    fill: Some("color.background".into()),
                    ..Style::default()
                })
                .child(sized(Element::video("camera", "camera"), 80.0, 40.0).style(Style::default().fit(self.0)))
        }
    }
    // Rows of 6 pixels: the top two black, the middle two white, the bottom two black; 8 pixels wide.
    let rows: Vec<u8> = [0, 0, 255, 255, 0, 0]
        .iter()
        .flat_map(|&value| std::iter::repeat_n([value, value, value, 255], 8).flatten())
        .collect();
    let frame = || VideoFrame::rgba(8, 6, rows.clone()).expect("an RGBA frame");
    let shown = |fit| {
        let videos = Videos::new();
        videos.publish("camera", frame());
        let mut harness = Harness::new(Fitted(fit)).size(100, 60).videos(videos);
        let frame = harness.frame().unwrap();
        let background = frame.pixel(95, 55);
        (frame.pixel(40, 2), frame.pixel(40, 20), frame.pixel(5, 20), background)
    };
    let (top, middle, side, background) = shown(zelazo_ir::MediaFit::Cover);
    assert_eq!(middle, Some([255, 255, 255, 255]));
    assert_eq!(
        top,
        Some([0, 0, 0, 255]),
        "the frame is 60 px tall in a box of 40, its top row is cut"
    );
    assert_eq!(side, Some([255, 255, 255, 255]), "it covers the whole width");
    assert_ne!(background, side);
    let (_, middle, side, background) = shown(zelazo_ir::MediaFit::Contain);
    assert_eq!(middle, Some([255, 255, 255, 255]));
    assert_eq!(
        side, background,
        "a 53 px wide frame leaves the left 13 px of the box as they were"
    );
    for (fit, (width, height)) in [
        (zelazo_ir::MediaFit::Fill, (80, 40)),
        (zelazo_ir::MediaFit::Contain, (53, 40)),
        (zelazo_ir::MediaFit::Cover, (80, 60)),
    ] {
        let videos = Videos::new();
        videos.publish("camera", frame());
        let mut harness = Harness::new(Fitted(fit)).size(100, 60).videos(videos.clone());
        harness.frame().unwrap();
        assert_eq!(
            videos.showing("camera"),
            Showing::Visible { width, height },
            "a decoder hears the size {fit:?} draws the picture at"
        );
    }
    let videos = Videos::new();
    videos.publish("camera", frame());
    let mut harness = Harness::new(Fitted(zelazo_ir::MediaFit::Contain))
        .size(100, 60)
        .videos(videos.clone());
    harness.frame().unwrap();
    let wide = [rows.clone(), rows.clone()].concat();
    videos.publish("camera", VideoFrame::rgba(16, 6, wide).expect("an RGBA frame"));
    harness.take_video_frames().unwrap();
    assert_eq!(
        videos.showing("camera"),
        Showing::Visible { width: 80, height: 30 },
        "the size of the frame taken, told before the take wakes its decoder"
    );
}

#[test]
fn decoders_are_told_which_streams_are_on_screen_and_how_large() {
    struct Strip;
    impl App for Strip {
        type Msg = ();
        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }
        fn view(&self, _: &ViewCx) -> Element<()> {
            Element::container("root")
                .layout(LayoutStyle {
                    direction: FlexDirection::Row,
                    overflow_x: Overflow::Clip,
                    padding: Edges::all(10.0),
                    gap: 10.0,
                    ..LayoutStyle::default()
                })
                .child(sized(Element::video("a", "a"), 60.0, 40.0))
                .child(sized(Element::video("b", "b"), 60.0, 40.0))
                .child(sized(Element::video("c", "c"), 60.0, 40.0))
                .child(sized(Element::video("a-again", "a"), 30.0, 20.0))
        }
    }
    let videos = Videos::new();
    let hidden = videos.source("c");
    assert_eq!(videos.showing("a"), Showing::Unknown, "no window has drawn yet");
    assert!(hidden.showing().wanted(), "a decoder decodes until it knows better");
    let mut harness = Harness::new(Strip).size(200, 120).scale(2.0).videos(videos.clone());
    harness.frame().unwrap();
    let box_120x80 = Showing::Visible { width: 120, height: 80 };
    assert_eq!(
        videos.showing("a"),
        box_120x80,
        "the larger of its two boxes, in physical pixels"
    );
    assert_eq!(videos.showing("b"), box_120x80, "partly clipped, still its whole box");
    assert_eq!(hidden.showing(), Showing::Hidden, "clipped away whole");
    assert_eq!(videos.showing("elsewhere"), Showing::Hidden, "not in the view");
    assert_eq!(hidden.wait_while_hidden(Duration::from_millis(5)), Showing::Hidden);
    harness.set_occluded(true);
    assert_eq!(videos.showing("a"), Showing::Hidden, "a minimized window shows nothing");
    harness.frame().unwrap();
    assert_eq!(
        videos.showing("a"),
        Showing::Hidden,
        "also after a frame built while minimized"
    );
    harness.set_occluded(false);
    assert_eq!(videos.showing("a"), box_120x80, "seen again without a new frame");
    let stats = harness.stats().unwrap();
    assert!(stats.videos.is_empty(), "nothing published, nothing counted");
    videos.publish("b", grey(30));
    let json = harness.stats_json().unwrap();
    assert!(json.contains("\"state\": \"visible\""), "{json}");
}

#[test]
fn a_frame_counts_as_presented_once_the_frame_that_took_it_is_rendered_and_only_where_it_is_shown() {
    let (mut harness, videos) = wall(Raster::Checked);
    assert_eq!(videos.render_device(), None);
    harness.frame().unwrap();
    assert!(
        !videos.render_device().unwrap().imports_dma_buf,
        "the CPU renderer draws a test's videos"
    );
    assert_eq!(videos.presented("left"), None, "published but never taken");
    videos.publish("nowhere", grey(1));
    harness.take_video_frames().unwrap();
    let taken = videos.latest("left").unwrap().sequence();
    videos.publish("left", grey(70));
    harness.frame().unwrap();
    let presented = videos.presented("left").unwrap();
    assert_eq!(presented.sequence, taken, "the frame drawn, not the newer one waiting");
    assert_eq!(videos.presented("nowhere"), None, "no view shows it");
    harness.frame().unwrap();
    assert_eq!(videos.presented("left"), Some(presented), "nothing new was taken");
    harness.take_video_frames().unwrap();
    harness.frame().unwrap();
    assert_eq!(videos.presented("left").unwrap().sequence, taken + 1);
    let stream = &harness.stats().unwrap().videos["left"];
    assert_eq!((stream.published, stream.presented), (2, 2));
}

#[test]
fn what_a_producer_reports_is_in_the_stats_also_for_a_stream_that_never_got_a_frame() {
    let (mut harness, videos) = wall(Raster::Checked);
    let camera = videos.source("camera");
    camera.report(ProducerReport {
        name: "test decoder".into(),
        received: 5,
        failed: 5,
        frame_time: Duration::from_micros(2500),
        last_error: Some("not a JPEG".into()),
        ..ProducerReport::default()
    });
    harness.frame().unwrap();
    let stats = harness.stats().unwrap();
    let stream = &stats.videos["camera"];
    assert_eq!((stream.published, stream.frame.as_ref()), (0, None));
    let producer = stream.producer.as_ref().expect("the report is listed");
    assert_eq!(
        (
            producer.received,
            producer.made,
            producer.failed,
            producer.frame_time_us
        ),
        (5, 0, 5, 2500)
    );
    assert_eq!(producer.last_error.as_deref(), Some("not a JPEG"));
    assert_eq!(stats.videos["left"].producer, None, "a producer that says nothing");
    let json = harness.stats_json().unwrap();
    assert!(json.contains("\"name\": \"test decoder\""), "{json}");
    videos.remove("camera");
    assert_eq!(harness.stats().unwrap().videos["camera"].producer, None);
}

#[test]
fn a_frame_drawn_from_other_media_shows_their_video_frames_and_leaves_the_harness_frame_alone() {
    let (mut harness, videos) = wall(Raster::Checked);
    let first = harness.frame().unwrap().clone();
    let drawn_from = zelazo_scene::MemoryAssets::default()
        .with_video("left", grey(40))
        .with_video("right", grey(200));
    videos.publish("left", grey(90));
    harness.take_video_frames().unwrap();
    assert!(
        harness.frame_drawn_from(&drawn_from).unwrap().data() == first.data(),
        "the frames a window drew from, not the newer one"
    );
    assert!(
        harness.frame().unwrap().data() != first.data(),
        "the harness shows the newer frame"
    );
}

#[test]
fn a_frame_published_while_the_view_is_rebuilt_is_not_a_repaint_mismatch() {
    let (mut harness, videos) = wall(Raster::Checked);
    harness.frame().unwrap();
    harness.take_video_frames().unwrap();
    harness.take_damage().unwrap();

    videos.publish("left", grey(90));
    harness.advance(16);
    harness.assert_clean();
    videos.publish("right", grey(10));
    assert_eq!(harness.take_video_frames().unwrap(), 1);
    harness.assert_clean();
}

/// A picture under a video, in a box that turns from one color to the other.
#[derive(Default)]
struct Lamp {
    lit: bool,
}

impl App for Lamp {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.lit = !self.lit;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let fill = if self.lit { "color.accent" } else { "color.surface" };
        Element::container("box")
            .style(Style {
                fill: Some(fill.into()),
                ..Style::default()
            })
            .child(sized(Element::image("picture", "picture"), 20.0, 20.0))
            .child(sized(Element::video("video", "left"), 60.0, 40.0))
    }
}

/// Publishes a frame of the video when the picture is asked for the time `at`.
struct Publishing {
    videos: Videos,
    asked: Rc<Cell<usize>>,
    at: Rc<Cell<Option<usize>>>,
}

impl Assets for Publishing {
    fn image(&self, _: &str) -> Option<Arc<Rgba8Image>> {
        self.asked.set(self.asked.get() + 1);
        if self.at.get() == Some(self.asked.get()) {
            self.videos.publish("left", grey(90));
        }
        Some(Arc::new(Rgba8Image {
            width: 1,
            height: 1,
            data: vec![255; 4],
        }))
    }
}

#[test]
fn a_frame_published_at_any_moment_of_the_repaint_check_is_not_a_mismatch() {
    let asks_of_a_frame = |at: Option<usize>| {
        let videos = Videos::new();
        videos.publish("left", grey(40));
        let (asked, moment) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(None)));
        let mut harness = Harness::new(Lamp::default())
            .size(WINDOW.0, WINDOW.1)
            .assets(Publishing {
                videos: videos.clone(),
                asked: Rc::clone(&asked),
                at: Rc::clone(&moment),
            })
            .videos(videos);
        harness.set_raster(Raster::Checked);
        harness.frame().unwrap();
        harness.take_video_frames().unwrap();
        harness.frame().unwrap();
        asked.set(0);
        moment.set(at);
        harness.send(());
        harness.frame().unwrap();
        harness.assert_clean();
        asked.get()
    };
    let asks = asks_of_a_frame(None);
    assert!(asks > 1, "both the whole frame and its regions are drawn");
    for at in 1..=asks {
        asks_of_a_frame(Some(at));
    }
}
