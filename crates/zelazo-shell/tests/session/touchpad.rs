//! Fingers that leave a touchpad while they scroll: the content glides on where the system sends no momentum.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;

const FRAME_MS: u64 = 16;
const LEFT: (f32, f32) = (50.0, 50.0);
const RIGHT: (f32, f32) = (150.0, 50.0);

#[derive(Clone, Debug)]
enum Msg {
    Row,
    Turned,
}

#[derive(Default)]
struct Lists {
    pressed: usize,
    /// The left list takes the wheel for itself.
    takes: bool,
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

fn list(name: &str) -> Element<Msg> {
    Element::container(name.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            overflow_y: Overflow::Scroll,
            ..sized(100.0, 100.0)
        })
        .with_children((0..100).map(|row| {
            Element::container(format!("{name}-{row}"))
                .layout(sized(80.0, 20.0))
                .on_press(Msg::Row)
        }))
}

impl App for Lists {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Row => self.pressed += 1,
            Msg::Turned => {}
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let left = if self.takes {
            list("left").on_wheel(|_| Some(Msg::Turned))
        } else {
            list("left")
        };
        Element::container("root").child(left).child(list("right"))
    }
}

struct Pad {
    session: Session<Lists>,
    now: u64,
}

impl Pad {
    fn new(app: Lists) -> Self {
        let mut session = Session::new(Server::new(Harness::new(app).size(200, 100)));
        session.scene().expect("a frame");
        session.pointer_moved(LEFT.0, LEFT.1);
        Self { session, now: 1000 }
    }

    fn wait(&mut self, ms: u64) {
        for _ in 0..ms / FRAME_MS {
            self.now += FRAME_MS;
            self.session.set_time(self.now);
            self.session.deliver_tasks();
            self.session.scene().expect("a frame");
        }
    }

    /// Ten frames of scrolling by `dy` each.
    fn swipe(&mut self, dy: f32) {
        for _ in 0..10 {
            self.wait(FRAME_MS);
            self.session.touchpad_scrolled(0.0, dy);
        }
    }

    fn offset(&mut self, list: &str) -> f64 {
        let ui = self.session.harness_mut().runtime().ui();
        ui.scroll.get(&list.into()).map_or(0.0, |offset| offset.y)
    }
}

#[test]
fn a_list_glides_on_after_the_fingers_left_and_comes_to_rest() {
    let mut pad = Pad::new(Lists::default());
    pad.swipe(10.0);
    assert_eq!(pad.offset("left"), 100.0);
    pad.session.touchpad_lifted();
    pad.wait(160);
    let on_its_way = pad.offset("left");
    // 10 units in 16 ms are 625 a second, which carries 130 on.
    assert!(on_its_way > 150.0, "{on_its_way}");
    pad.wait(2000);
    let rest = pad.offset("left");
    assert!((225.0..236.0).contains(&rest), "{rest}");
    assert!(!pad.session.needs_frame());
    pad.session.harness_mut().assert_clean();
}

#[test]
fn fingers_that_rested_before_they_left_leave_the_list_where_it_is() {
    let mut pad = Pad::new(Lists::default());
    pad.swipe(10.0);
    pad.wait(160);
    pad.session.touchpad_lifted();
    pad.wait(500);
    assert_eq!(pad.offset("left"), 100.0);
}

#[test]
fn the_glide_belongs_to_the_list_it_began_in() {
    let mut pad = Pad::new(Lists::default());
    pad.swipe(10.0);
    pad.session.touchpad_lifted();
    pad.session.pointer_moved(RIGHT.0, RIGHT.1);
    pad.wait(2000);
    assert!(pad.offset("left") > 200.0);
    assert_eq!(pad.offset("right"), 0.0);
}

#[test]
fn a_turn_the_other_way_and_a_press_stop_the_glide() {
    let mut pad = Pad::new(Lists::default());
    pad.swipe(10.0);
    pad.session.touchpad_lifted();
    pad.wait(64);
    let before = pad.offset("left");
    pad.session.touchpad_scrolled(0.0, -5.0);
    assert!((pad.offset("left") - (before - 5.0)).abs() < 1.0);
    let turned = pad.offset("left");
    pad.wait(500);
    assert_eq!(pad.offset("left"), turned);

    pad.swipe(10.0);
    pad.session.touchpad_lifted();
    pad.wait(64);
    pad.session.button(true, pad.now);
    let caught = pad.offset("left");
    pad.session.button(false, pad.now);
    pad.wait(500);
    assert_eq!(pad.offset("left"), caught);
    assert_eq!(
        pad.session.harness().app().pressed,
        0,
        "the press only stopped the list"
    );
}

#[test]
fn a_node_that_takes_the_wheel_for_itself_does_not_glide() {
    let mut pad = Pad::new(Lists {
        takes: true,
        ..Lists::default()
    });
    pad.swipe(10.0);
    pad.session.touchpad_lifted();
    pad.wait(500);
    assert_eq!(pad.offset("left"), 0.0);
}
