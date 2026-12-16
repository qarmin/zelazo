//! Background tasks in a window: a result must reach the application even though the job has left the pending count
//! by the time its waker runs.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use zelazo_app::{App, Clock, Element, Runtime, Task, ThreadPool, ViewCx};
use zelazo_ir::Effects;
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Load,
    Loaded(u32),
}

#[derive(Default)]
struct Loader {
    loaded: Option<u32>,
}

impl App for Loader {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Load => Task::run(|| Msg::Loaded(42)),
            Msg::Loaded(value) => {
                self.loaded = Some(value);
                Task::none()
            }
        }
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::text("value", format!("{:?}", self.loaded))
    }
}

#[test]
fn a_finished_task_reaches_the_application_when_its_waker_is_handled() {
    let (woken, wakes) = mpsc::channel();
    let count = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&count);
    let waker: zelazo_app::Waker = Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        let _ = woken.send(());
    });
    let runtime = Runtime::new(
        Loader::default(),
        Box::new(ThreadPool::new(1, Some(&waker))),
        Clock::default(),
    );
    let mut harness = Harness::with_runtime(runtime).size(200, 100);
    harness.send(Msg::Load);
    let mut session = Session::new(Server::new(harness));
    session.scene().expect("the first frame");
    wakes.recv_timeout(Duration::from_secs(10)).expect("the task to finish");
    assert_eq!(
        session.harness().runtime().pending_tasks(),
        0,
        "the job already left the count"
    );
    assert!(!session.needs_frame());

    session.deliver_tasks();
    assert_eq!(session.harness().app().loaded, Some(42));
    assert!(session.needs_frame(), "the window has to show the result");
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[derive(Default)]
struct Notice {
    shown: bool,
}

impl App for Notice {
    type Msg = bool;

    fn update(&mut self, shown: bool) -> Task<bool> {
        self.shown = shown;
        if shown {
            Task::after(Duration::from_millis(1500), false)
        } else {
            Task::none()
        }
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        Element::text("notice", if self.shown { "Saved" } else { "" })
    }
}

#[test]
fn a_window_sleeps_until_the_next_timer_and_delivers_it_on_time() {
    let mut harness = Harness::new(Notice::default()).size(200, 100);
    harness.send(true);
    let mut session = Session::new(Server::new(harness));
    session.set_time(0);
    session.scene().expect("the first frame");
    assert_eq!(session.next_timer_ms(), Some(1500), "the window wakes then");
    session.set_time(1499);
    session.deliver_tasks();
    assert!(session.harness().app().shown);
    session.set_time(1500);
    session.deliver_tasks();
    assert!(!session.harness().app().shown, "hidden on time");
    assert!(session.needs_frame(), "and shown on screen");
    assert_eq!(
        session.next_timer_ms(),
        None,
        "nothing left to wake for: idle stays at 0 frames"
    );
}

struct Fading;

impl App for Fading {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("button")
            .layout(zelazo_ir::LayoutStyle {
                size: zelazo_ir::Size {
                    width: zelazo_ir::Dimension::Px(100.0),
                    height: zelazo_ir::Dimension::Px(40.0),
                },
                ..zelazo_ir::LayoutStyle::default()
            })
            .style(zelazo_ir::Style {
                fill: Some("color.accent".into()),
                effects: Effects {
                    motion: Some("motion.quick".into()),
                    ..Effects::default()
                }
                .into(),
                ..zelazo_ir::Style::default()
            })
            .on_press(())
    }
}

#[test]
fn a_window_wakes_for_every_frame_of_a_transition_and_then_sleeps() {
    let mut session = Session::new(Server::new(Harness::new(Fading).size(200, 100)));
    session.set_time(0);
    session.scene().expect("the first frame");
    assert_eq!(session.next_timer_ms(), None);
    session.pointer_moved(20.0, 20.0);
    session.scene().expect("the hover frame");
    let mut frames = 0;
    while let Some(due) = session.next_timer_ms() {
        session.set_time(due);
        session.deliver_tasks();
        assert!(session.needs_frame(), "woken for a frame at {due}");
        let damage = session.scene().expect("a frame of the transition").damage;
        // Near the end of an ease-out the color rounds to the same value: only the early frames must change.
        if due < 64 {
            assert!(
                damage.is_none_or(|regions| !regions.is_empty()),
                "a frame at {due} must repaint the button, or the window shows no transition"
            );
        }
        frames += 1;
        assert!(frames < 20, "the transition ends");
    }
    assert!(frames >= 7, "120 ms at a frame every 16 ms: {frames}");
}

#[test]
fn holding_timers_for_the_owed_frame_does_not_owe_another() {
    let mut session = Session::new(Server::new(Harness::new(Loader::default()).size(200, 100)));
    session.scene().expect("the first frame");
    assert!(!session.needs_frame());
    session.harness_mut().hold_timers(true);
    session.harness_mut().hold_timers(false);
    assert!(!session.needs_frame(), "a still window would redraw for ever");
}
