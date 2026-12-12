//! One video hub drawn by several windows: each takes its own frames, and decoders hear what all of them show.

use zelazo_app::{App, Element, Task, ViewCx, WindowSpec};
use zelazo_ir::{Dimension, LayoutStyle, Role, Size, WindowId};
use zelazo_test::Harness;
use zelazo_video::{Showing, VideoFrame, Videos};

const POPOUT: WindowId = WindowId(1);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    PopOut,
    Closed,
}

#[derive(Default)]
struct Monitor {
    popped_out: bool,
}

fn camera(key: &str, (width, height): (f32, f32)) -> Element<Msg> {
    Element::video(key, "camera").layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    })
}

impl App for Monitor {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.popped_out = msg == Msg::PopOut;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("main").child(camera("tile", (60.0, 40.0))).child(
            Element::new("pop-out", Role::Button)
                .named("Pop out")
                .on_press(Msg::PopOut),
        )
    }

    fn windows(&self) -> Vec<WindowSpec> {
        if self.popped_out {
            vec![WindowSpec::new(POPOUT, "Camera", 400, 300)]
        } else {
            Vec::new()
        }
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<Msg> {
        Element::container("popout").child(camera("large", (320.0, 240.0)))
    }

    fn window_closed(&self, _: WindowId) -> Option<Msg> {
        Some(Msg::Closed)
    }
}

fn grey(value: u8) -> VideoFrame {
    VideoFrame::i420(8, 6, [vec![value; 48], vec![128; 24]].concat()).expect("an I420 frame")
}

#[test]
fn a_stream_shown_in_two_windows_is_wanted_at_its_larger_size_and_each_window_takes_its_frames() {
    let videos = Videos::new();
    let source = videos.source("camera");
    source.push(grey(10));
    let mut h = Harness::new(Monitor::default()).size(200, 150).videos(videos);
    h.frame().unwrap();
    let small = Showing::Visible { width: 60, height: 40 };
    let large = Showing::Visible {
        width: 320,
        height: 240,
    };
    assert_eq!(source.showing(), small);

    h.click("pop-out").unwrap();
    assert!(h.select_window(POPOUT));
    h.frame().unwrap();
    assert_eq!(source.showing(), large);
    assert!(h.select_window(WindowId::MAIN));
    h.frame().unwrap();
    assert_eq!(
        source.showing(),
        large,
        "the main window drawing last does not shrink it"
    );
    h.set_occluded(true);
    assert_eq!(source.showing(), large, "minimizing one window leaves the other's");

    let sequence = source.push(grey(90));
    h.set_occluded(false);
    assert!(h.take_video_frames().unwrap() > 0);
    assert!(source.unseen(), "the pop-out has not taken it");
    assert!(h.select_window(POPOUT));
    assert!(
        h.take_video_frames().unwrap() > 0,
        "the pop-out draws the new frame too"
    );
    assert!(!source.unseen());
    h.frame().unwrap();
    assert_eq!(source.presented().map(|shown| shown.sequence), Some(sequence));

    assert!(h.close_window(POPOUT));
    assert_eq!(h.windows(), [WindowId::MAIN]);
    assert_eq!(source.showing(), small, "the closed window wants nothing");
}
