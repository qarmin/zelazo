//! `picture_box`: an inner box where a picture of a known size lands by its fit, for marks over a camera picture.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, MediaFit, Polyline, Position, Size, Style, Token};
use zelazo_test::Harness;
use zelazo_video::{VideoFrame, Videos};
use zelazo_widgets::picture_box;

struct Camera {
    fit: MediaFit,
}

impl App for Camera {
    type Msg = MediaFit;

    fn update(&mut self, fit: MediaFit) -> Task<MediaFit> {
        self.fit = fit;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<MediaFit> {
        let video = Element::video("camera", "camera").layout(LayoutStyle {
            grow: 1.0,
            ..LayoutStyle::default()
        });
        let cross = Element::line(
            "cross",
            Polyline::new(vec![[0.5, 0.0], [0.5, 1.0]], 2.0).butt().in_box(),
        )
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(0.0),
                right: Some(0.0),
                bottom: Some(0.0),
                left: Some(0.0),
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            foreground: Some(Token::new("#ff0000")),
            ..Style::default()
        });
        Element::container("tile")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(300.0),
                },
                ..LayoutStyle::default()
            })
            .child(picture_box(cx, "picture", Some((1600, 900)), self.fit, [video, cross]))
    }
}

fn rect(h: &mut Harness<Camera>, key: &str) -> (f32, f32, f32, f32) {
    let rect = h.rect(key).expect("laid out");
    (rect.x, rect.y, rect.width, rect.height)
}

#[test]
fn the_inner_box_lands_where_the_fit_draws_the_picture_and_follows_the_box() {
    let videos = Videos::new();
    videos.publish("camera", VideoFrame::rgba(16, 9, vec![0; 16 * 9 * 4]).expect("a frame"));
    let mut h = Harness::new(Camera { fit: MediaFit::Contain })
        .size(400, 400)
        .videos(videos);
    assert_eq!(rect(&mut h, "picture"), (0.0, 0.0, 400.0, 300.0));
    // Layout rounds edges to whole pixels: 37.5 lands on 38.
    assert_eq!(
        rect(&mut h, "picture-picture"),
        (0.0, 38.0, 400.0, 225.0),
        "16:9 in 400x300"
    );
    assert_eq!(rect(&mut h, "camera"), (0.0, 38.0, 400.0, 225.0));

    h.resize(800, 400);
    assert_eq!(
        rect(&mut h, "picture-picture"),
        (133.0, 0.0, 534.0, 300.0),
        "bars at the sides now, the box built again for its new size"
    );
    let frame = h.frame().expect("a frame");
    assert_eq!(
        frame.pixel(400, 150),
        Some([255, 0, 0, 255]),
        "the cross down the picture's middle"
    );

    h.send(MediaFit::Cover);
    assert_eq!(
        rect(&mut h, "picture-picture"),
        (0.0, -75.0, 800.0, 450.0),
        "as large as covers the box, cut by it"
    );
    h.assert_clean();
}

#[test]
fn before_the_size_is_known_the_inner_box_fills_the_outer_one() {
    struct Unknown;
    impl App for Unknown {
        type Msg = ();
        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }
        fn view(&self, cx: &ViewCx) -> Element<()> {
            Element::container("tile")
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(320.0),
                        height: Dimension::Px(200.0),
                    },
                    ..LayoutStyle::default()
                })
                .child(picture_box(cx, "picture", None, MediaFit::Contain, []))
        }
    }
    let mut h = Harness::new(Unknown).size(400, 300);
    let inner = h.rect("picture-picture").expect("laid out");
    assert_eq!((inner.width, inner.height), (320.0, 200.0));
}

#[derive(Default)]
struct Following {
    builds: std::sync::atomic::AtomicUsize,
}

impl App for Following {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        self.builds.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let video = Element::video("camera", "camera").layout(LayoutStyle {
            grow: 1.0,
            ..LayoutStyle::default()
        });
        Element::container("tile")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(400.0),
                    height: Dimension::Px(400.0),
                },
                ..LayoutStyle::default()
            })
            .child(picture_box(
                cx,
                "picture",
                cx.picture_size("camera"),
                MediaFit::Contain,
                [video],
            ))
    }
}

#[test]
fn a_view_that_reads_a_picture_size_is_built_again_when_the_size_changes_not_for_every_frame() {
    let videos = Videos::new();
    let mut h = Harness::new(Following::default()).size(400, 400).videos(videos.clone());
    h.runtime_mut().check_views(false);
    h.frame().expect("a frame");
    let inner = |h: &mut Harness<Following>| {
        let rect = h.rect("picture-picture").expect("laid out");
        (rect.width, rect.height)
    };
    assert_eq!(inner(&mut h), (400.0, 400.0), "no frame yet");
    let builds = |h: &Harness<Following>| h.app().builds.load(std::sync::atomic::Ordering::Relaxed);

    let frame = |width: u32, height: u32| VideoFrame::rgba(width, height, vec![0; (width * height * 4) as usize]);
    videos.publish("camera", frame(16, 9).expect("a frame"));
    h.take_video_frames().expect("taken");
    assert_eq!(inner(&mut h), (400.0, 225.0), "the first frame's shape");
    let after_first = builds(&h);

    videos.publish("camera", frame(16, 9).expect("a frame"));
    h.take_video_frames().expect("taken");
    h.frame().expect("a frame");
    assert_eq!(builds(&h), after_first, "a frame of the same size builds nothing");

    videos.publish("camera", frame(32, 18).expect("a frame"));
    h.take_video_frames().expect("taken");
    assert_eq!(builds(&h), after_first + 1, "a decoder that changed its size");
    assert_eq!(inner(&mut h), (400.0, 225.0));

    videos.publish("camera", frame(4, 3).expect("a frame"));
    h.take_video_frames().expect("taken");
    assert_eq!(inner(&mut h), (400.0, 300.0), "a new shape builds the view again");
    assert_eq!(builds(&h), after_first + 2);
    h.assert_clean();
}
