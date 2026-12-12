//! A press that stays down: the node is told when the hold starts, again and again while it lasts, and when it
//! ends; the release of a hold is not a click.
use zelazo_app::{App, Element, HOLD_MS, Hold, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{button, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Erase,
    Type,
    Alternatives,
    Choose,
    Show,
    Open,
    Spin,
}

#[derive(Default)]
struct Keys {
    seen: Vec<Msg>,
}

impl App for Keys {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.seen.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "keys",
            Space::Md,
            [
                button(cx, "backspace", "Backspace")
                    .on_press(Msg::Erase)
                    .on_hold(|hold| matches!(hold, Hold::Repeat(_)).then_some(Msg::Erase)),
                button(cx, "letter", "e")
                    .on_press(Msg::Type)
                    .on_hold(|hold| match hold {
                        Hold::Started => Some(Msg::Alternatives),
                        Hold::Released => Some(Msg::Choose),
                        Hold::Repeat(_) => None,
                    }),
                button(cx, "plain", "Plain").on_press(Msg::Type),
                button(cx, "tumbler", "5")
                    .on_press(Msg::Show)
                    .on_hold_after(800, |hold| match hold {
                        Hold::Started => Some(Msg::Open),
                        Hold::Repeat(_) => Some(Msg::Spin),
                        Hold::Released => None,
                    }),
            ],
        )
    }
}

#[test]
fn a_short_press_is_a_click_and_a_long_one_repeats_without_clicking() {
    let mut ui = Harness::new(Keys::default()).size(320, 240);
    ui.press_down("backspace").unwrap();
    assert_eq!(ui.runtime().next_timer_ms(), Some(ui.clock().now_ms() + HOLD_MS));
    ui.advance(400);
    ui.release("backspace").unwrap();
    assert_eq!(ui.app().seen, [Msg::Erase], "let go before the hold: one click");
    assert_eq!(ui.runtime().next_timer_ms(), None, "nothing is held any more");

    ui.press_down("backspace").unwrap();
    ui.advance(500);
    assert_eq!(ui.app().seen.len(), 1, "the hold started; this key only repeats");
    ui.advance(100);
    assert_eq!(ui.app().seen.len(), 2, "the first repeat comes 600 ms after the press");
    ui.advance(100);
    assert_eq!(ui.app().seen.len(), 4, "then one every 50 ms");
    ui.release("backspace").unwrap();
    assert_eq!(ui.app().seen.len(), 4, "the end of a hold is not a click");
    ui.advance(1000);
    assert_eq!(ui.app().seen.len(), 4, "and nothing repeats after it");
    ui.assert_clean();
}

#[test]
fn a_hold_tells_its_start_and_its_end() {
    let mut ui = Harness::new(Keys::default()).size(320, 240);
    ui.press_down("letter").unwrap();
    ui.advance(499);
    assert_eq!(ui.app().seen, []);
    ui.advance(1);
    assert_eq!(ui.app().seen, [Msg::Alternatives]);
    ui.advance(2000);
    assert_eq!(ui.app().seen, [Msg::Alternatives], "the repeats are not for this key");
    ui.release("letter").unwrap();
    assert_eq!(ui.app().seen, [Msg::Alternatives, Msg::Choose]);

    ui.click("letter").unwrap();
    assert_eq!(ui.app().seen.last(), Some(&Msg::Type));
    ui.press_down("plain").unwrap();
    assert_eq!(
        ui.runtime().next_timer_ms(),
        None,
        "a node without on_hold keeps no clock running"
    );
    ui.advance(2000);
    ui.release("plain").unwrap();
    assert_eq!(ui.app().seen.last(), Some(&Msg::Type), "however long, it is a click");
}

#[test]
fn a_press_that_leaves_or_pans_holds_nothing() {
    let mut ui = Harness::new(Keys::default()).size(320, 240).drag_scrolls(true);
    let key = ui.rect("letter").unwrap();
    let (x, y) = (key.x + key.width / 2.0, key.y + key.height / 2.0);
    ui.press_down(Selector::Point(x, y)).unwrap();
    ui.drag_to(x, y + 40.0).unwrap();
    ui.advance(2000);
    assert_eq!(ui.app().seen, [], "the finger moved away: a pan, not a hold");
    ui.release(Selector::Point(x, y + 40.0)).unwrap();
    assert_eq!(ui.app().seen, []);

    ui.press_down("letter").unwrap();
    ui.pointer_leave();
    ui.advance(2000);
    assert_eq!(ui.app().seen, []);
}

#[test]
fn a_node_may_start_its_hold_later_and_a_release_before_that_is_a_click() {
    let mut ui = Harness::new(Keys::default()).size(320, 240);
    ui.press_down("tumbler").unwrap();
    assert_eq!(ui.runtime().next_timer_ms(), Some(ui.clock().now_ms() + 800));
    ui.advance(700);
    ui.release("tumbler").unwrap();
    assert_eq!(ui.app().seen, [Msg::Show], "past the usual 500 ms, still a click");

    ui.press_down("tumbler").unwrap();
    ui.advance(799);
    assert_eq!(ui.app().seen, [Msg::Show]);
    ui.advance(1);
    assert_eq!(ui.app().seen, [Msg::Show, Msg::Open]);
    ui.advance(99);
    assert_eq!(ui.app().seen.len(), 2, "the repeats keep their 100 ms after the start");
    ui.advance(1);
    assert_eq!(ui.app().seen.last(), Some(&Msg::Spin));
    ui.release("tumbler").unwrap();
    assert_eq!(
        ui.app().seen.last(),
        Some(&Msg::Spin),
        "the end of a hold is not a click"
    );
    ui.assert_clean();
}
