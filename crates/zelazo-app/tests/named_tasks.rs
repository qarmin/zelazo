//! `Task::named` and `Task::cancel`: the answers of a task that was replaced or cancelled never reach `update`.

use std::{
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use zelazo_app::{App, Clock, Element, Runtime, Task, ThreadPool, ViewCx};

type Tasks = Arc<Mutex<Vec<Task<Msg>>>>;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    /// Returns the next of the tasks the test prepared.
    Start,
    Heard(u32),
    /// Heard, and cancels the task of that name.
    Cancel(&'static str),
}

struct Listener {
    tasks: Tasks,
    heard: Vec<u32>,
}

impl App for Listener {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Start => self.tasks.lock().expect("no panics").remove(0),
            Msg::Heard(number) => {
                self.heard.push(number);
                Task::none()
            }
            Msg::Cancel(name) => Task::cancel(name),
        }
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("root")
    }
}

fn started(tasks: impl IntoIterator<Item = Task<Msg>>) -> Runtime<Listener> {
    let tasks: Vec<_> = tasks.into_iter().collect();
    let count = tasks.len();
    let mut runtime = Runtime::with_inline_executor(Listener {
        tasks: Arc::new(Mutex::new(tasks)),
        heard: Vec::new(),
    });
    for _ in 0..count {
        runtime.send(Msg::Start);
    }
    runtime
}

fn heard(number: u32) -> Task<Msg> {
    Task::run(move || Msg::Heard(number))
}

#[test]
fn only_the_newest_task_of_a_name_is_heard() {
    let mut runtime = started([
        heard(1).named("search"),
        heard(2),
        heard(3).named("load"),
        heard(4).named("search"),
    ]);
    runtime.settle(Duration::from_secs(5));
    assert_eq!(runtime.app().heard, [2, 3, 4]);
}

#[test]
fn a_cancelled_task_is_silent_and_its_name_is_free_again() {
    let mut runtime = started([heard(1).named("search"), Task::cancel("search"), Task::cancel("nobody")]);
    runtime.settle(Duration::from_secs(5));
    assert!(runtime.app().heard.is_empty());
    let mut runtime = started([Task::cancel("search"), heard(2).named("search")]);
    runtime.settle(Duration::from_secs(5));
    assert_eq!(runtime.app().heard, [2]);
}

#[test]
fn an_answer_that_waits_behind_the_message_that_cancels_it_is_dropped_too() {
    let mut runtime = started([
        Task::run(|| Msg::Cancel("search")),
        heard(1).named("search"),
        Task::stream(|sender| {
            sender.send(Msg::Heard(2));
            Msg::Heard(3)
        })
        .named("search"),
        heard(4),
    ]);
    runtime.inbox().send(Msg::Cancel("search"));
    assert!(runtime.pump() > 0);
    assert_eq!(
        runtime.app().heard,
        [4],
        "both were finished when the pump delivered the cancel"
    );
}

#[test]
fn a_name_covers_what_is_batched_in_it_and_the_timers_it_sets() {
    let batch = Task::batch([
        heard(1),
        Task::after(Duration::from_millis(50), Msg::Heard(2)),
        heard(3).named("inner"),
        Task::read_clipboard(|_| Msg::Heard(4)),
        Task::window_picture(|_| Msg::Heard(5)),
        Task::copy_to_clipboard("copied"),
    ]);
    let mut runtime = started([batch.named("page"), Task::cancel("page")]);
    assert_eq!(runtime.next_timer_ms(), None, "nothing wakes up for a cancelled timer");
    runtime.clock().advance(100);
    runtime.settle(Duration::from_secs(5));
    let picture = zelazo_app::WindowPicture {
        width: 1,
        height: 1,
        rgba: vec![0; 4].into(),
    };
    assert_eq!(runtime.give_window_picture(&picture), 0);
    assert!(runtime.app().heard.is_empty(), "{:?}", runtime.app().heard);
    assert_eq!(
        runtime.platform().clipboard_text().as_deref(),
        Some("copied"),
        "what a task does at once is done"
    );
}

#[test]
fn a_debounced_search_needs_one_name() {
    let after = |number| Task::after(Duration::from_millis(100), Msg::Heard(number)).named("search");
    let mut runtime = started([after(1), after(2)]);
    runtime.clock().advance(100);
    runtime.settle(Duration::from_secs(5));
    assert_eq!(runtime.app().heard, [2]);
}

#[test]
fn a_stream_on_a_thread_learns_that_it_was_cancelled_and_stops() {
    let (begun, wait_for_begin) = mpsc::channel();
    let (stopped, wait_for_stop) = mpsc::channel();
    let endless = Task::stream(move |sender| {
        begun.send(()).expect("the test waits");
        while !sender.is_cancelled() {
            std::thread::yield_now();
        }
        sender.send(Msg::Heard(1));
        stopped.send(()).expect("the test waits");
        Msg::Heard(2)
    })
    .map(|msg| msg)
    .named("endless");
    let mut runtime = Runtime::new(
        Listener {
            tasks: Arc::new(Mutex::new(vec![endless, Task::cancel("endless")])),
            heard: Vec::new(),
        },
        Box::new(ThreadPool::new(1, None)),
        Clock::default(),
    );
    runtime.send(Msg::Start);
    wait_for_begin.recv_timeout(Duration::from_secs(10)).expect("it begins");
    runtime.send(Msg::Start);
    wait_for_stop.recv_timeout(Duration::from_secs(10)).expect("it stops");
    runtime.settle(Duration::from_secs(10));
    assert!(runtime.app().heard.is_empty());
}

#[test]
fn a_replay_reproduces_what_was_heard() {
    let mut runtime = started([heard(1).named("search"), heard(2).named("search")]);
    runtime.settle(Duration::from_secs(5));
    let unused = Arc::new(Mutex::new(vec![Task::none(), Task::none()]));
    let replayed = Runtime::replay(
        Listener {
            tasks: unused,
            heard: Vec::new(),
        },
        runtime.log(),
    );
    assert_eq!(replayed.app().heard, [2]);
}
