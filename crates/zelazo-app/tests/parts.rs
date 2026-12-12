//! An application made of parts with messages of their own (`Element::map`, `Task::map`) and fed by a thread of
//! its own (`Inbox`).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, EventData, Inbox, Runtime, Source, Task, ViewCx, Waker};
use zelazo_ir::{NodeKey, Role, Value};

/// A part: a counter that knows nothing of the application around it.
#[derive(Default)]
struct Counter {
    count: u32,
    name: String,
}

#[derive(Clone, Debug, PartialEq)]
enum CounterMsg {
    Add,
    Name(String),
}

impl Counter {
    fn update(&mut self, msg: CounterMsg) -> Task<CounterMsg> {
        match msg {
            CounterMsg::Add => {
                self.count += 1;
                Task::run(|| CounterMsg::Name("from a task".to_owned()))
            }
            CounterMsg::Name(name) => {
                self.name = name;
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx, prefix: &str) -> Element<CounterMsg> {
        let field = Element::new(format!("{prefix}-name"), Role::TextInput)
            .named("Name")
            .state(zelazo_ir::State {
                value: Some(Value::Text(self.name.clone())),
                ..zelazo_ir::State::default()
            })
            .on_change(|value| match value {
                Value::Text(text) => CounterMsg::Name(text),
                _ => CounterMsg::Name(String::new()),
            });
        let button = Element::new(format!("{prefix}-add"), Role::Button)
            .named("Add")
            .on_press(CounterMsg::Add);
        // A memo inside a part: built every time once the part is mapped, and still right.
        let label = cx.memo(&format!("{prefix}-label"), &self.count, || {
            Element::text(format!("{prefix}-count"), self.count.to_string())
        });
        Element::container(prefix.to_owned()).with_children([field, button, label])
    }
}

#[derive(Default)]
struct Whole {
    left: Counter,
    right: Counter,
    ticks: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Left(CounterMsg),
    Right(CounterMsg),
    Tick,
}

impl App for Whole {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Left(msg) => self.left.update(msg).map(Msg::Left),
            Msg::Right(msg) => self.right.update(msg).map(Msg::Right),
            Msg::Tick => {
                self.ticks += 1;
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        Element::container("root")
            .child(self.left.view(cx, "left").map(Msg::Left))
            .child(cx.memo("right", &(self.right.count, &self.right.name), || {
                self.right.view(cx, "right").map(Msg::Right)
            }))
    }
}

fn text(runtime: &Runtime<Whole>, key: &str) -> String {
    let node = runtime.node().find(&NodeKey::new(key)).expect("the node");
    match &node.kind {
        zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(text)) => text.clone(),
        other => panic!("{key} is {other:?}"),
    }
}

#[test]
fn the_messages_and_tasks_of_a_part_reach_the_part_they_came_from() {
    let mut runtime = Runtime::with_inline_executor(Whole::default());
    assert!(
        runtime.view_diagnostics().is_empty(),
        "{:?}",
        runtime.view_diagnostics()
    );
    let msg = runtime.dispatch(&NodeKey::new("right-add"), &EventData::Press).unwrap();
    assert_eq!(msg, Msg::Right(CounterMsg::Add));
    let typed = EventData::Change(Value::Text("Ola".to_owned()));
    let msg = runtime.dispatch(&NodeKey::new("left-name"), &typed).unwrap();
    assert_eq!(
        msg,
        Msg::Left(CounterMsg::Name("Ola".to_owned())),
        "a handler that reads the event"
    );
    assert_eq!((runtime.app().left.count, runtime.app().right.count), (0, 1));
    assert_eq!(runtime.pump(), 1, "the part's task came back as a message of the whole");
    assert_eq!(runtime.app().right.name, "from a task");
    assert_eq!(runtime.app().left.name, "Ola");

    // Pressed again through a view that kept the left part's memo inside the map and the right part's around it.
    for round in 2..5 {
        runtime.dispatch(&NodeKey::new("right-add"), &EventData::Press).unwrap();
        runtime.dispatch(&NodeKey::new("left-add"), &EventData::Press).unwrap();
        runtime.pump();
        assert_eq!(
            (runtime.app().left.count, runtime.app().right.count),
            (round - 1, round)
        );
        assert_eq!(
            (text(&runtime, "left-count"), text(&runtime, "right-count")),
            ((round - 1).to_string(), round.to_string())
        );
    }
    assert!(
        runtime.view_diagnostics().is_empty(),
        "{:?}",
        runtime.view_diagnostics()
    );
}

#[test]
fn a_thread_of_the_application_sends_messages_that_the_next_pump_delivers_and_wakes_the_window() {
    let inbox = Inbox::new();
    let mut runtime = Runtime::with_inline_executor(Whole::default());
    runtime.listen(&inbox);
    assert_eq!(runtime.pump(), 0);
    let woken = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&woken);
    let waker: Waker = Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    inbox.send(Msg::Tick);
    inbox.set_waker(Arc::clone(&waker));
    assert_eq!(
        woken.load(Ordering::SeqCst),
        1,
        "what was sent before the window listened wakes it at once"
    );
    let sender = inbox.clone();
    std::thread::spawn(move || {
        for _ in 0..20 {
            sender.send(Msg::Tick);
        }
        sender.send(Msg::Left(CounterMsg::Name("published".to_owned())));
    })
    .join()
    .expect("the thread");
    assert_eq!((woken.load(Ordering::SeqCst), inbox.len()), (22, 22));
    assert_eq!(runtime.pump(), 22);
    assert_eq!(
        (runtime.app().ticks, runtime.app().left.name.as_str()),
        (21, "published")
    );
    assert!(inbox.is_empty());
    assert_eq!(
        runtime.log().entries.len(),
        22,
        "what came is in the log, so a replay has it"
    );
    assert!(
        runtime.log().entries.iter().all(|entry| entry.source == Source::Inbox),
        "and marked as coming from the inbox"
    );
}
