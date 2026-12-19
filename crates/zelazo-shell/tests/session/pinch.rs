//! Zoom gestures in a window: two fingers, the wheel with Ctrl and a touchpad pinch zoom a zoom view.

use zelazo_app::{App, Element, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_protocol::Server;
use zelazo_shell::{Finger, Session};
use zelazo_test::Harness;
use zelazo_widgets::{ZoomInput, ZoomState, zoom_view};

#[derive(Default)]
struct Photo {
    zoom: ZoomState,
    pressed: usize,
    wheel_zooms: bool,
}

impl App for Photo {
    type Msg = ZoomInput;

    fn update(&mut self, input: ZoomInput) -> Task<ZoomInput> {
        self.pressed += usize::from(input == ZoomInput::Pressed);
        self.zoom.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ZoomInput> {
        let view = zoom_view(cx, "zoom", &self.zoom);
        let view = if self.wheel_zooms { view.wheel_zooms() } else { view };
        let photo = view.build(Element::container("photo"), |input| input);
        Element::container("root").child(Element::container("box").child(photo).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(100.0),
            },
            ..LayoutStyle::default()
        }))
    }
}

fn session() -> Session<Photo> {
    Session::new(Server::new(Harness::new(Photo::default()).size(300, 200)))
}

fn photo(session: &mut Session<Photo>) -> (f32, f32, f32, f32) {
    session.paint().expect("a frame");
    let rect = session.harness_mut().rect("photo").expect("laid out");
    // Steps of a finger multiply to a zoom a few ulps from the round one.
    let near = |value: f32| (value * 100.0).round() / 100.0;
    (near(rect.x), near(rect.y), near(rect.width), near(rect.height))
}

#[test]
fn two_fingers_zoom_around_their_middle_and_take_the_first_one_s_press_away() {
    let mut session = session();
    let (x, y, ..) = photo(&mut session);
    session.touch(1, Finger::Down, (x + 40.0, y + 50.0), 100);
    session.touch(1, Finger::Moved, (x + 40.0, y + 50.0), 110);
    session.touch(2, Finger::Down, (x + 80.0, y + 50.0), 120);
    // Spread from 40 to 80 units apart around the same middle: twice as large.
    session.touch(1, Finger::Moved, (x + 30.0, y + 50.0), 130);
    session.touch(2, Finger::Moved, (x + 90.0, y + 50.0), 140);
    session.touch(1, Finger::Moved, (x + 20.0, y + 50.0), 150);
    session.touch(2, Finger::Moved, (x + 100.0, y + 50.0), 160);
    assert!(session.needs_frame(), "the zoom waits for the frame");
    assert_eq!(
        photo(&mut session),
        (x - 60.0, y - 50.0, 400.0, 200.0),
        "around the middle at 60, 50"
    );
    assert!((session.harness().app().zoom.zoom() - 2.0).abs() < 1e-4);
    session.touch(2, Finger::Up, (x + 100.0, y + 50.0), 170);
    session.touch(1, Finger::Moved, (x + 150.0, y + 80.0), 180);
    session.touch(1, Finger::Up, (x + 150.0, y + 80.0), 190);
    assert_eq!(
        photo(&mut session),
        (x - 60.0, y - 50.0, 400.0, 200.0),
        "the finger left behind moves nothing"
    );
    assert_eq!(
        session.harness().app().pressed,
        1,
        "the first finger's press was taken away, never a click"
    );
    assert_eq!(session.harness().runtime().ui().pressed, None);
}

#[test]
fn the_wheel_with_ctrl_and_a_touchpad_pinch_zoom_where_the_pointer_is() {
    let mut session = session();
    let (x, y, ..) = photo(&mut session);
    session.pointer_moved(x + 100.0, y + 50.0);
    session.set_modifiers(Modifiers::CTRL);
    session.wheel(0.0, -200.0);
    session.wheel(0.0, -200.0);
    assert_eq!(
        photo(&mut session),
        (x - 100.0, y - 50.0, 400.0, 200.0),
        "two turns of 200 units double it"
    );
    session.set_modifiers(Modifiers::NONE);
    session.wheel(0.0, 30.0);
    assert_eq!(
        photo(&mut session),
        (x - 100.0, y - 80.0, 400.0, 200.0),
        "without Ctrl the wheel scrolls"
    );
    session.touchpad_pinch(-0.5);
    assert_eq!(
        photo(&mut session),
        (x, y, 200.0, 100.0),
        "half as large: the whole again"
    );
    assert_eq!(session.harness().app().zoom.zoom(), 1.0);
}

#[test]
fn a_zoom_view_that_asked_for_it_zooms_with_the_plain_wheel_and_scrolls_with_ctrl() {
    let mut session = Session::new(Server::new(
        Harness::new(Photo {
            wheel_zooms: true,
            ..Photo::default()
        })
        .size(300, 200),
    ));
    let (x, y, ..) = photo(&mut session);
    session.pointer_moved(x + 100.0, y + 50.0);
    session.wheel(0.0, -200.0);
    session.wheel(0.0, -200.0);
    assert_eq!(
        photo(&mut session),
        (x - 100.0, y - 50.0, 400.0, 200.0),
        "two plain turns of 200 units double it"
    );
    session.set_modifiers(Modifiers::CTRL);
    session.wheel(0.0, 30.0);
    assert_eq!(
        photo(&mut session),
        (x - 100.0, y - 80.0, 400.0, 200.0),
        "with Ctrl the wheel scrolls"
    );
    assert!((session.harness().app().zoom.zoom() - 2.0).abs() < 1e-4);
}

#[derive(Default)]
struct Dial {
    turned: f32,
    zoomed: f32,
}

impl App for Dial {
    type Msg = zelazo_app::Pinch;

    fn update(&mut self, step: zelazo_app::Pinch) -> Task<zelazo_app::Pinch> {
        self.turned += step.rotation;
        self.zoomed += step.scale.log2();
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<zelazo_app::Pinch> {
        Element::container("root").child(Element::container("dial").on_pinch(|step| step).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(100.0),
            },
            ..LayoutStyle::default()
        }))
    }
}

#[test]
fn two_fingers_and_a_touchpad_turn_a_node_clockwise() {
    let mut session = Session::new(Server::new(Harness::new(Dial::default()).size(300, 200)));
    session.paint().expect("a frame");
    let rect = session.harness_mut().rect("dial").expect("laid out");
    let (x, y) = (rect.x, rect.y);
    session.touch(1, Finger::Down, (x + 60.0, y + 50.0), 100);
    session.touch(2, Finger::Down, (x + 140.0, y + 50.0), 110);
    // The second finger swings from the right of the first to below it: a quarter turn clockwise on the screen.
    session.touch(2, Finger::Moved, (x + 60.0, y + 90.0), 120);
    session.paint().expect("a frame");
    let app = session.harness().app();
    assert!(
        (app.turned - std::f32::consts::FRAC_PI_2).abs() < 1e-4,
        "turned {}",
        app.turned
    );
    assert!(
        (app.zoomed + 1.0).abs() < 1e-4,
        "the distance went from 80 to 40: a halving too"
    );
    session.touch(2, Finger::Up, (x + 60.0, y + 90.0), 130);
    session.touch(1, Finger::Up, (x + 60.0, y + 50.0), 140);

    session.pointer_moved(x + 100.0, y + 50.0);
    session.touchpad_rotation(-90.0);
    session.paint().expect("a frame");
    let turned = session.harness().app().turned;
    assert!(turned.abs() < 1e-4, "a quarter back the other way: {turned}");
}
