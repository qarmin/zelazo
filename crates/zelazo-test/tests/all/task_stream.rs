use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::button;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Start,
    StartMapped,
    Progress(u32),
    Done,
    Wrapped(Box<Self>),
}

#[derive(Default)]
struct Copier {
    seen: Vec<Msg>,
}

impl App for Copier {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Start => Task::stream(|sender| {
                for step in 1..=3 {
                    sender.send(Msg::Progress(step));
                }
                Msg::Done
            }),
            Msg::StartMapped => Task::stream(|sender| {
                sender.send(Msg::Progress(9));
                Msg::Done
            })
            .map(|msg| Msg::Wrapped(Box::new(msg))),
            other => {
                self.seen.push(other);
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        button(cx, "start", "Start").on_press(Msg::Start)
    }
}

#[test]
fn a_stream_delivers_what_it_sent_in_order_before_its_last_message() {
    let mut h = Harness::new(Copier::default());
    h.click("start").unwrap();
    h.settle();
    assert_eq!(
        h.app().seen,
        [Msg::Progress(1), Msg::Progress(2), Msg::Progress(3), Msg::Done]
    );
}

#[test]
fn a_mapped_stream_wraps_every_message() {
    let mut h = Harness::new(Copier::default());
    h.runtime_mut().send(Msg::StartMapped);
    h.settle();
    assert_eq!(
        h.app().seen,
        [
            Msg::Wrapped(Box::new(Msg::Progress(9))),
            Msg::Wrapped(Box::new(Msg::Done))
        ]
    );
}
