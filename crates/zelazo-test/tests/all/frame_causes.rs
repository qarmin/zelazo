//! Why a frame was drawn (`FrameCauses`): what a window that should be idle is busy with.

use std::time::Duration;

use zelazo_app::{App, Element, Source, Task, ViewCx};
use zelazo_ir::{Dimension, Effects, EventKind, LayoutStyle, NodeKey, Size, Style};
use zelazo_test::{FrameCauses, Harness, MessageCause, Reason};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Tick(u32),
    Quiet,
    Pressed { password: String },
}

#[derive(Default)]
struct Clocked {
    ticks: u32,
}

const TICK: Duration = Duration::from_secs(1);

impl App for Clocked {
    type Msg = Msg;

    fn init(&mut self) -> Task<Msg> {
        Task::after(TICK, Msg::Tick(1))
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tick(by) => {
                self.ticks += by;
                Task::after(TICK, Msg::Tick(by))
            }
            Msg::Quiet => Task::keep_view(),
            Msg::Pressed { password } => {
                self.ticks += u32::try_from(password.len()).unwrap_or(0);
                Task::none()
            }
        }
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let layout = LayoutStyle {
            size: Size {
                width: Dimension::Px(80.0),
                height: Dimension::Px(30.0),
            },
            ..LayoutStyle::default()
        };
        let style = Style {
            fill: Some("color.accent".into()),
            effects: Effects {
                motion: Some("motion.quick".into()),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        };
        let password = "secret".to_owned();
        Element::container("root")
            .child(Element::text("ticks", self.ticks.to_string()))
            .child(
                Element::container("save")
                    .layout(layout)
                    .style(style)
                    .on_press(Msg::Pressed { password }),
            )
    }
}

fn shown() -> Harness<Clocked> {
    let mut h = Harness::new(Clocked::default()).size(200, 100);
    h.frame().expect("a frame");
    h.take_damage().expect("a frame");
    h.take_frame_causes();
    h
}

fn message(name: &str, source: Source) -> MessageCause {
    MessageCause {
        name: name.to_owned(),
        source,
        count: 1,
    }
}

#[test]
fn the_first_frame_is_for_the_window() {
    let mut h = Harness::new(Clocked::default()).size(200, 100);
    h.frame().unwrap();
    assert!(h.frame_causes().reasons.contains(&Reason::Window));
}

#[test]
fn a_timer_names_its_message_and_not_what_it_carries() {
    let mut h = shown();
    h.clock().advance(1000);
    h.pump_tasks();
    h.frame().unwrap();
    let causes = h.take_frame_causes();
    assert_eq!(
        causes,
        FrameCauses {
            reasons: vec![Reason::Message],
            messages: vec![message("Tick", Source::Timer)],
            moving: Vec::new(),
        }
    );
    assert_eq!(causes.to_string(), "message Tick (timer)");
    assert_eq!(h.take_frame_causes(), FrameCauses::default(), "taken once");
}

#[test]
fn a_press_is_the_pointer_and_the_message_of_its_node() {
    let mut h = shown();
    h.click("save").unwrap();
    let stats = h.stats_json().unwrap();
    let causes = h.frame_causes();
    assert!(causes.reasons.contains(&Reason::Pointer), "{causes:?}");
    let press = Source::Event {
        key: NodeKey::new("save"),
        event: EventKind::Press,
    };
    assert_eq!(causes.messages, [message("Pressed", press)]);
    assert!(stats.contains("\"name\": \"Pressed\""), "{stats}");
    assert!(!stats.contains("secret"), "{stats}");
}

#[test]
fn a_color_on_its_way_names_its_node() {
    let mut h = shown();
    h.hover("save").unwrap();
    h.frame().unwrap();
    h.take_frame_causes();
    h.clock().advance(32);
    h.frame().unwrap();
    let causes = h.take_frame_causes();
    assert_eq!(causes.reasons, [Reason::Transition]);
    assert_eq!(causes.moving, [NodeKey::new("save")]);
    assert_eq!(causes.to_string(), "transition save");
}

#[test]
fn what_changed_nothing_is_no_cause_of_the_next_frame() {
    let mut h = shown();
    h.send(Msg::Quiet);
    h.frame().unwrap();
    assert_eq!(h.take_frame_causes(), FrameCauses::default());

    h.send(Msg::Tick(1));
    h.send(Msg::Tick(1));
    h.frame().unwrap();
    let causes = h.take_frame_causes();
    assert_eq!(causes.reasons, [Reason::Message]);
    assert_eq!((causes.messages.len(), causes.messages[0].count), (1, 2));
}
