//! Timers and holds with more than one window: the application's timers wait while any window owes a frame, a hold
//! belongs to the window it was pressed in and waits only for that window's frame, and it comes due whichever window
//! is active.

use std::time::Duration;

use zelazo_app::{App, Element, EventData, HOLD_MS, Hold, Runtime, Task, ViewCx, WindowSpec};
use zelazo_ir::{NodeKey, Role, WindowId};

const TOOLS: WindowId = WindowId(1);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Start,
    Tick,
    More,
}

#[derive(Default)]
struct Ticker {
    ticks: u32,
    more: u32,
}

impl App for Ticker {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Start => return Task::after(Duration::from_millis(100), Msg::Tick),
            Msg::Tick => self.ticks += 1,
            Msg::More => self.more += 1,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("main").child(Element::new("start", Role::Button).named("Start").on_press(Msg::Start))
    }

    fn windows(&self) -> Vec<WindowSpec> {
        vec![WindowSpec::new(TOOLS, "Tools", 200, 100)]
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<Msg> {
        Element::container("tools").child(
            Element::new("more", Role::Button)
                .named("More")
                .on_hold(|hold| matches!(hold, Hold::Started).then_some(Msg::More)),
        )
    }
}

fn key(key: &str) -> NodeKey {
    NodeKey::new(key)
}

fn held_in_tools() -> Runtime<Ticker> {
    let mut runtime = Runtime::with_inline_executor(Ticker::default());
    runtime.select_window(TOOLS);
    runtime.press_held(Some(&key("more")));
    runtime.select_window(WindowId::MAIN);
    runtime
}

#[test]
fn a_hold_in_another_window_comes_due_while_the_main_one_is_active() {
    let mut runtime = held_in_tools();
    assert_eq!(runtime.next_timer_ms(), Some(HOLD_MS));
    runtime.clock().advance(HOLD_MS);
    runtime.pump();
    assert_eq!(runtime.app().more, 1);
    assert_eq!(runtime.active_window(), WindowId::MAIN, "the main window stays active");
}

#[test]
fn a_hold_waits_only_for_the_frame_of_its_own_window() {
    let mut runtime = held_in_tools();
    runtime.hold_timers(true);
    runtime.clock().advance(HOLD_MS);
    runtime.pump();
    assert_eq!(
        runtime.app().more,
        1,
        "the main window owes a frame, the tools window does not"
    );

    let mut runtime = held_in_tools();
    runtime.hold_timers_of(TOOLS, true);
    runtime.clock().advance(HOLD_MS);
    runtime.pump();
    assert_eq!(runtime.app().more, 0, "the tools window owes a frame");
    runtime.hold_timers_of(TOOLS, false);
    runtime.pump();
    assert_eq!(runtime.app().more, 1);
}

#[test]
fn the_timers_wait_until_every_window_has_drawn_the_frame_it_owes() {
    let mut runtime = Runtime::with_inline_executor(Ticker::default());
    runtime.dispatch(&key("start"), &EventData::Press).unwrap();
    runtime.hold_timers(true);
    runtime.hold_timers_of(TOOLS, true);
    runtime.clock().advance(100);
    runtime.pump();
    assert_eq!(runtime.timer_holds(), [WindowId::MAIN, TOOLS]);
    runtime.hold_timers(false);
    runtime.pump();
    assert_eq!(runtime.app().ticks, 0, "the tools window still owes its frame");
    runtime.hold_timers_of(TOOLS, false);
    runtime.pump();
    assert_eq!(runtime.app().ticks, 1);
}

#[test]
fn a_window_that_is_not_open_holds_nothing() {
    let mut runtime = Runtime::with_inline_executor(Ticker::default());
    runtime.hold_timers_of(WindowId(7), true);
    assert!(runtime.timer_holds().is_empty(), "not open");
    runtime.hold_timers_of(TOOLS, true);
    assert_eq!(runtime.timer_holds(), [TOOLS]);
}
