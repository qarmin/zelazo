//! The zoom view: a double press zooms in around the point pressed, a button zooms around the middle, a drag moves the
//! zoomed picture, keys zoom the focused view, and a video inside is decoded at its zoomed size.
use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_scene::{Op, Part};
use zelazo_test::{Action, Explore, Harness, Selector};
use zelazo_video::{Showing, VideoFrame, Videos};
use zelazo_widgets::{ZoomInput, ZoomState, button, column, zoom_view};

#[derive(Default)]
struct Viewer {
    zoom: ZoomState,
}

impl App for Viewer {
    type Msg = ZoomInput;

    fn update(&mut self, input: ZoomInput) -> Task<ZoomInput> {
        self.zoom.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ZoomInput> {
        let view = zoom_view(cx, "zoom", &self.zoom).max(4.0);
        let zoom_in = button(cx, "in", "Zoom in").on_press(view.by(2.0));
        let box_ = Element::container("box")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(400.0),
                    height: Dimension::Px(300.0),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(view.build(Element::video("picture", "camera"), |input| input));
        column(cx, "root", Space::Xs, [zoom_in, box_])
    }
}

fn rect(ui: &mut Harness<Viewer>, key: &str) -> (f32, f32, f32, f32) {
    let rect = ui.rect(key).expect("on screen");
    (rect.x, rect.y, rect.width, rect.height)
}

#[test]
fn a_double_press_zooms_in_around_its_point_and_out_again_past_the_largest_zoom() {
    let videos = Videos::new();
    videos.publish(
        "camera",
        VideoFrame::rgba(1600, 1200, vec![0; 1600 * 1200 * 4]).expect("a frame"),
    );
    let mut ui = Harness::new(Viewer::default()).size(500, 400).videos(videos.clone());
    ui.frame().expect("a frame");
    let (x, y, width, height) = rect(&mut ui, "zoom");
    assert_eq!((width, height), (400.0, 300.0));
    assert_eq!(rect(&mut ui, "picture"), (x, y, 400.0, 300.0));
    assert_eq!(
        videos.showing("camera"),
        Showing::Visible {
            width: 400,
            height: 300
        }
    );

    ui.click_times(Selector::at("picture", 100.0, 50.0), 2)
        .expect("a double press");
    ui.frame().expect("a frame");
    assert_eq!(ui.app().zoom.zoom(), 2.0);
    assert_eq!(
        rect(&mut ui, "picture"),
        (x - 100.0, y - 50.0, 800.0, 600.0),
        "the point pressed stays under the pointer"
    );
    assert_eq!(rect(&mut ui, "zoom"), (x, y, 400.0, 300.0), "the box keeps its size");
    assert_eq!(
        videos.showing("camera"),
        Showing::Visible {
            width: 800,
            height: 600
        },
        "the decoder hears the zoomed size"
    );

    // The same spot of the box again: content point (100 + 100, 50 + 50) at twice the zoom.
    ui.click_times(Selector::Point(x + 100.0, y + 50.0), 2)
        .expect("a double press");
    ui.frame().expect("a frame");
    assert_eq!(ui.app().zoom.zoom(), 4.0);
    assert_eq!(rect(&mut ui, "picture"), (x - 300.0, y - 150.0, 1600.0, 1200.0));

    ui.click_times(Selector::Point(x + 10.0, y + 10.0), 2)
        .expect("a double press");
    ui.frame().expect("a frame");
    assert_eq!(ui.app().zoom.zoom(), 1.0, "past the largest zoom it shows the whole");
    assert_eq!(rect(&mut ui, "picture"), (x, y, 400.0, 300.0));

    ui.click(Selector::Point(x + 10.0, y + 10.0)).expect("a single press");
    assert_eq!(ui.app().zoom.zoom(), 1.0);
}

#[test]
fn a_button_zooms_around_the_middle_and_a_drag_moves_the_zoomed_picture() {
    let mut ui = Harness::new(Viewer::default()).size(500, 400);
    ui.frame().expect("a frame");
    let (x, y, ..) = rect(&mut ui, "zoom");
    ui.click("in").expect("the button");
    ui.frame().expect("a frame");
    assert_eq!(ui.app().zoom.zoom(), 2.0);
    assert_eq!(
        rect(&mut ui, "picture"),
        (x - 200.0, y - 150.0, 800.0, 600.0),
        "the middle of the box stays in the middle"
    );
    ui.click("in").expect("the button");
    ui.click("in").expect("the button");
    assert_eq!(ui.app().zoom.zoom(), 4.0, "no further than the largest zoom");
    ui.frame().expect("a frame");
    assert_eq!(rect(&mut ui, "picture"), (x - 600.0, y - 450.0, 1600.0, 1200.0));

    ui.drag(
        Selector::Point(x + 200.0, y + 150.0),
        Selector::Point(x + 260.0, y + 190.0),
    )
    .expect("a drag");
    ui.frame().expect("a frame");
    assert_eq!(rect(&mut ui, "picture"), (x - 540.0, y - 410.0, 1600.0, 1200.0));
    assert_eq!(ui.app().zoom.zoom(), 4.0, "a drag is no press");
}

#[test]
fn a_pinch_zooms_by_its_factor_around_its_point_step_by_step() {
    let mut ui = Harness::new(Viewer::default()).size(500, 400);
    ui.frame().expect("a frame");
    let (x, y, ..) = rect(&mut ui, "zoom");
    let at = Selector::Point(x + 100.0, y + 50.0);
    ui.pinch(at.clone(), 1.5)
        .expect("a step")
        .expect("the zoom view hears it");
    ui.pinch(at.clone(), 1.5)
        .expect("a step")
        .expect("the zoom view hears it");
    ui.frame().expect("a frame");
    assert_eq!(ui.app().zoom.zoom(), 2.25);
    assert_eq!(
        rect(&mut ui, "picture"),
        (x - 125.0, y - 62.5, 900.0, 675.0),
        "the point between the fingers stays between them"
    );
    ui.pinch(at, 0.1).expect("a step");
    ui.frame().expect("a frame");
    assert_eq!(ui.app().zoom.zoom(), 1.0, "no smaller than the whole");
    assert_eq!(rect(&mut ui, "picture"), (x, y, 400.0, 300.0));
    assert_eq!(ui.pinch("in", 2.0).expect("a step"), None, "the button does not zoom");
}

#[test]
fn with_the_focus_on_it_plus_and_minus_zoom_around_the_middle_and_zero_shows_the_whole() {
    let mut ui = Harness::new(Viewer::default()).size(500, 400);
    ui.frame().expect("a frame");
    let (x, y, ..) = rect(&mut ui, "zoom");
    ui.focus("zoom-content").expect("a tab stop");
    ui.key(Key::Char('+')).expect("a key");
    ui.frame().expect("a frame");
    assert_eq!(rect(&mut ui, "picture"), (x - 200.0, y - 150.0, 800.0, 600.0));
    ui.key(Key::Char('=')).expect("a key");
    ui.key(Key::Char('-')).expect("a key");
    ui.frame().expect("a frame");
    assert_eq!(ui.app().zoom.zoom(), 2.0);
    ui.key(Key::Char('0')).expect("a key");
    ui.frame().expect("a frame");
    assert_eq!(rect(&mut ui, "picture"), (x, y, 400.0, 300.0));
    ui.key(Key::Char('-')).expect("a key");
    assert_eq!(ui.app().zoom.zoom(), 1.0, "no smaller than the whole");
    assert!(ui.tree().expect("a tree").deaf_tab_stops().is_empty());
}

#[test]
fn the_arrows_move_a_zoomed_picture_as_far_as_it_reaches() {
    let mut ui = Harness::new(Viewer::default()).size(500, 400);
    ui.frame().expect("a frame");
    let (x, y, ..) = rect(&mut ui, "zoom");
    ui.focus("zoom-content").expect("a tab stop");
    ui.key(Key::Right).expect("a key");
    assert_eq!(
        ui.app().zoom,
        ZoomState::default(),
        "the whole picture has nowhere to go"
    );
    ui.key(Key::Char('+')).expect("a key");
    ui.key(Key::Right).expect("a key");
    ui.key(Key::Up).expect("a key");
    ui.frame().expect("a frame");
    assert_eq!(rect(&mut ui, "picture"), (x - 240.0, y - 120.0, 800.0, 600.0));
    for _ in 0..12 {
        ui.key(Key::Right).expect("a key");
        ui.key(Key::Down).expect("a key");
    }
    ui.frame().expect("a frame");
    assert_eq!(
        rect(&mut ui, "picture"),
        (x - 400.0, y - 300.0, 800.0, 600.0),
        "its end"
    );
    assert_eq!(ui.app().zoom.zoom(), 2.0);
}

#[test]
fn the_ring_runs_round_the_view_over_its_content_however_far_it_is_zoomed() {
    let mut ui = Harness::new(Viewer::default()).size(500, 400);
    ui.key(Key::Tab).expect("the button");
    ui.key(Key::Tab).expect("the view");
    for zoom in [1.0, 2.0, 4.0] {
        assert_eq!(ui.app().zoom.zoom(), zoom);
        let view = ui.rect("zoom").expect("on screen");
        let (list, _) = ui.display_list().expect("a frame");
        let picture = list
            .commands
            .iter()
            .position(|command| command.key.as_str() == "picture");
        let rings: Vec<usize> = (0..list.commands.len())
            .filter(|&index| list.commands[index].part == Part::Focus)
            .collect();
        assert_eq!(rings.len(), 1, "one ring at {zoom}");
        assert!(picture < Some(rings[0]), "over the content at {zoom}");
        let Op::Stroke { rect, .. } = list.commands[rings[0]].op else {
            panic!("a ring is a stroke")
        };
        assert_eq!(rect, view, "at {zoom}");
        ui.key(Key::Char('+')).expect("a key");
    }
}

#[test]
fn the_explorer_pinches_a_zoom_view_and_finds_nothing_wrong() {
    let videos = Videos::new();
    videos.publish(
        "camera",
        VideoFrame::rgba(16, 12, vec![0; 16 * 12 * 4]).expect("a frame"),
    );
    let mut ui = Harness::new(Viewer::default()).size(500, 400).videos(videos);
    let report = ui
        .explore(&Explore::new(7).steps(120).blind_percent(0))
        .expect("an exploration");
    assert!(report.passed(), "{}", report.summary());
    let pinched = report
        .steps
        .iter()
        .filter(|step| {
            matches!(&step.action, Action::Pinch { key, .. } if key.as_str() == "zoom") && step.refused.is_none()
        })
        .count();
    assert!(pinched > 0, "{:#?}", report.steps);
    ui.monkey(7, 300)
        .expect("no fault from random steps with pinches among them");
}
