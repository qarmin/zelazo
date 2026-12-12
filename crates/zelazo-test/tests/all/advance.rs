//! `Harness::advance` stops the clock at everything that comes due on the way, as a window wakes for each: a clock
//! that re-arms its timer from the message of the last one ticks once per period of the advance.

use std::time::Duration;

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;

#[derive(Default)]
struct Stopwatch {
    seconds: u32,
    stamps: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Start,
    Tick(u64),
}

impl App for Stopwatch {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let next = |at: u64| Task::after(Duration::from_millis(1000), Msg::Tick(at + 1000));
        match msg {
            Msg::Start => next(0),
            Msg::Tick(at) => {
                self.seconds += 1;
                self.stamps.push(at);
                next(at)
            }
        }
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        Element::text("seconds", self.seconds.to_string())
    }
}

#[test]
fn a_timer_set_by_a_timer_fires_within_the_same_advance() {
    let mut ui = Harness::new(Stopwatch::default());
    ui.send(Msg::Start);
    ui.advance(3500);
    assert_eq!(ui.app().seconds, 3);
    assert_eq!(ui.app().stamps, [1000, 2000, 3000]);
    assert_eq!(ui.clock().now_ms(), 3500);
    ui.advance(499);
    assert_eq!(ui.app().seconds, 3, "the next tick is due at 4000");
    ui.advance(1);
    assert_eq!(ui.text("seconds").as_deref(), Some("4"));
}
