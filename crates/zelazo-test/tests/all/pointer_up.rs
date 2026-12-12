//! A momentary control: the button going down starts something, the button going up stops it wherever the pointer
//! ends and also when the press is lost.
use zelazo_app::{App, Element, Hold, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{button, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Start,
    Stop,
    Clicked,
    HoldEnded,
}

#[derive(Default)]
struct Jog {
    seen: Vec<Msg>,
}

impl App for Jog {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.seen.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "jog",
            Space::Md,
            [
                button(cx, "up", "Up")
                    .on_press(Msg::Clicked)
                    .on_pointer_down(|_| Msg::Start)
                    .on_pointer_up(Msg::Stop),
                button(cx, "held", "Held")
                    .on_press(Msg::Clicked)
                    .on_pointer_up(Msg::Stop)
                    .on_hold(|hold| (hold == Hold::Released).then_some(Msg::HoldEnded)),
                button(cx, "other", "Other").on_press(Msg::Clicked),
            ],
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
