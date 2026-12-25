//! A momentary control: the button going down starts something, the button going up stops it wherever the pointer
//! ends and also when the press is lost.
use zelazo_app::{App, Element, Hold, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, NodeKey, Overflow, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{button, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Start,
    Stop,
    Clicked,
    HoldEnded,
    Change(Up),
}

/// What became of the button "up".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Up {
    #[default]
    There,
    Disabled,
    Gone,
}

#[derive(Default)]
struct Jog {
    seen: Vec<Msg>,
    up: Up,
}

impl App for Jog {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Change(up) => self.up = up,
            heard => self.seen.push(heard),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let up = (self.up != Up::Gone).then(|| {
            button(cx, "up", "Up")
                .disabled(self.up == Up::Disabled)
                .on_press(Msg::Clicked)
                .on_pointer_down(|_| Msg::Start)
                .on_pointer_up(Msg::Stop)
        });
        column(
            cx,
            "jog",
            Space::Md,
            up.into_iter().chain([
                button(cx, "held", "Held")
                    .on_press(Msg::Clicked)
                    .on_pointer_up(Msg::Stop)
                    .on_hold(|hold| (hold == Hold::Released).then_some(Msg::HoldEnded)),
                button(cx, "other", "Other").on_press(Msg::Clicked),
            ]),
        )
    }
}

#[test]
fn the_release_is_told_wherever_it_happens_and_a_click_still_follows() {
    let mut ui = Harness::new(Jog::default()).size(320, 240);
    ui.click("up").unwrap();
    assert_eq!(ui.app().seen, [Msg::Start, Msg::Stop, Msg::Clicked]);

    ui.press_down("up").unwrap();
    ui.release("other").unwrap();
    assert_eq!(
        ui.app().seen[3..],
        [Msg::Start, Msg::Stop],
        "released elsewhere: no click, but the stop"
    );

    ui.press_down("held").unwrap();
    ui.advance(1000);
    ui.release("held").unwrap();
    assert_eq!(
        ui.app().seen[5..],
        [Msg::HoldEnded, Msg::Stop],
        "the end of the hold comes first"
    );
    ui.assert_clean();
}

#[test]
fn a_lost_press_is_a_release_too() {
    let mut ui = Harness::new(Jog::default()).size(320, 240).drag_scrolls(true);
    ui.press_down("up").unwrap();
    ui.pointer_leave();
    assert_eq!(ui.app().seen, [Msg::Start, Msg::Stop], "the pointer left the window");

    let key = ui.rect("up").unwrap();
    let (x, y) = (key.x + key.width / 2.0, key.y + key.height / 2.0);
    ui.press_down(Selector::Point(x, y)).unwrap();
    ui.drag_to(x, y + 40.0).unwrap();
    assert_eq!(
        ui.app().seen[2..],
        [Msg::Start, Msg::Stop],
        "the finger began to scroll"
    );
    ui.release(Selector::Point(x, y + 40.0)).unwrap();
    assert_eq!(ui.app().seen.len(), 4, "told once");
}

/// The buttons in a page that scrolls, touched by a finger.
struct Page(Jog);

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.0.update(msg)
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let below = Element::container("below").layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(900.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                ..LayoutStyle::default()
            })
            .with_children([self.0.view(cx), below])
    }
}

fn touched(key: &str) -> (Harness<Page>, f32, f32) {
    let mut ui = Harness::new(Page(Jog::default())).size(320, 240).drag_scrolls(true);
    let rect = ui.rect(key).expect("a button");
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    ui.press_down(Selector::Point(x, y)).expect("a press");
    (ui, x, y)
}

#[test]
fn a_finger_that_rests_starts_a_momentary_button_before_it_lifts() {
    let (mut ui, x, y) = touched("up");
    ui.advance(90);
    assert_eq!(ui.app().0.seen, [], "it may still scroll");
    ui.advance(20);
    assert_eq!(ui.app().0.seen, [Msg::Start]);
    assert_eq!(
        ui.runtime().ui().pressed.as_ref().map(NodeKey::as_str),
        Some("up"),
        "and it looks pressed"
    );
    ui.advance(400);
    assert_eq!(ui.app().0.seen, [Msg::Start], "told once");
    ui.release(Selector::Point(x, y)).unwrap();
    assert_eq!(ui.app().0.seen, [Msg::Start, Msg::Stop, Msg::Clicked]);

    let (mut ui, x, y) = touched("up");
    ui.release(Selector::Point(x, y)).unwrap();
    assert_eq!(ui.app().0.seen, [Msg::Start, Msg::Stop, Msg::Clicked], "a quick tap");
}

#[test]
fn a_finger_that_scrolls_stops_what_it_started_and_nothing_else() {
    let (mut ui, x, y) = touched("up");
    ui.advance(150);
    ui.drag_to(x, y - 60.0).unwrap();
    assert_eq!(ui.app().0.seen, [Msg::Start, Msg::Stop], "it rested first");
    ui.release(Selector::Point(x, y - 60.0)).unwrap();
    assert_eq!(ui.app().0.seen.len(), 2);

    let (mut ui, x, y) = touched("up");
    ui.drag_to(x, y - 60.0).unwrap();
    ui.release(Selector::Point(x, y - 60.0)).unwrap();
    assert_eq!(ui.app().0.seen, [], "a swipe across it never pressed it");

    let (mut ui, ..) = touched("up");
    ui.cancel_press();
    assert_eq!(ui.app().0.seen, [], "nor did a touch the system took away");
}

#[test]
fn a_button_switched_off_under_an_undecided_finger_neither_starts_nor_stops() {
    for up in [Up::Disabled, Up::Gone] {
        for rest_ms in [0, 200] {
            let (mut ui, x, y) = touched("up");
            ui.send(Msg::Change(up));
            ui.advance(rest_ms);
            drop(ui.release(Selector::Point(x, y)));
            assert_eq!(ui.app().0.seen, [], "{up:?} after {rest_ms} ms");
            assert_eq!(ui.runtime().ui().pressed, None, "{up:?} after {rest_ms} ms");
        }
    }
}

#[test]
fn a_button_switched_off_after_it_started_still_stops() {
    let (mut ui, x, y) = touched("up");
    ui.advance(150);
    ui.send(Msg::Change(Up::Disabled));
    drop(ui.release(Selector::Point(x, y)));
    assert_eq!(ui.app().0.seen, [Msg::Start, Msg::Stop]);
}
