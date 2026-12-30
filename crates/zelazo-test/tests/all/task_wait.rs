//! An application whose task starts the next one for as long as it runs (a service asked every tenth of a second)
//! does not hold a request that moves its clock for the whole patience of `settle` every time.

use std::time::{Duration, Instant};

use zelazo_app::{App, Clock, Element, Runtime, Task, ThreadPool, ViewCx};
use zelazo_test::Harness;

#[derive(Default)]
struct Asking {
    answers: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct Answer {
    more: u32,
}

impl App for Asking {
    type Msg = Answer;

    fn update(&mut self, answer: Answer) -> Task<Answer> {
        self.answers += 1;
        let Some(more) = answer.more.checked_sub(1) else {
            return Task::none();
        };
        Task::run(move || {
            std::thread::sleep(Duration::from_millis(100));
            Answer { more }
        })
    }

    fn view(&self, _cx: &ViewCx) -> Element<Answer> {
        Element::text("answers", self.answers.to_string())
    }
}

fn on_threads(more: u32) -> Harness<Asking> {
    let runtime = Runtime::new(Asking::default(), Box::new(ThreadPool::new(1, None)), Clock::default());
    let mut ui = Harness::with_runtime(runtime).size(200, 100);
    ui.wait_as_in_window();
    ui.send(Answer { more });
    ui
}

#[test]
fn an_application_that_never_rests_is_waited_for_once() {
    let mut ui = on_threads(u32::MAX);
    let started = Instant::now();
    ui.settle();
    assert!(
        started.elapsed() >= Duration::from_millis(900),
        "{:?}",
        started.elapsed()
    );
    assert!(ui.app().answers > 2);
    for _ in 0..8 {
        ui.advance(100);
    }
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
}

#[test]
fn tasks_that_end_are_waited_for_again() {
    let mut ui = on_threads(12);
    ui.settle();
    assert!(ui.app().answers < 13, "more work than one wait is long");
    let started = Instant::now();
    while ui.app().answers < 13 && started.elapsed() < Duration::from_secs(20) {
        ui.settle();
    }
    ui.settle();
    ui.send(Answer { more: 5 });
    ui.settle();
    assert_eq!(ui.app().answers, 19, "half a second of work, all in one wait");
}
