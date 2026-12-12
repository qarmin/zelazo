use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use zelazo_app::{App, Element, Runtime, Task, ViewCx};
use zelazo_ir::{CheckState, NodeKey, Role, State, Value};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Msg {
    Inc,
    Rename(String),
    Volume(f64),
    Load,
    Loaded(u32),
    Boom,
    Focused(String),
    Blurred(String),
    ToggleSecond,
    Pressed(String),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Demo {
    pub(crate) count: i32,
    pub(crate) name: String,
    pub(crate) volume: f64,
    pub(crate) loaded: Option<u32>,
    pub(crate) focus_events: Vec<String>,
    pub(crate) second_visible: bool,
    pub(crate) loads_started: Arc<AtomicUsize>,
}

impl Demo {
    pub(crate) fn with_second() -> Self {
        Self {
            second_visible: true,
            ..Self::default()
        }
    }
}

impl PartialEq for Demo {
    fn eq(&self, other: &Self) -> bool {
        (
            self.count,
            &self.name,
            self.volume.to_bits(),
            self.loaded,
            &self.focus_events,
            self.second_visible,
        ) == (
            other.count,
            &other.name,
            other.volume.to_bits(),
            other.loaded,
            &other.focus_events,
            other.second_visible,
        )
    }
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Inc => self.count += 1,
            Msg::Rename(name) => self.name = name,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Load => {
                let started = Arc::clone(&self.loads_started);
                return Task::run(move || {
                    started.fetch_add(1, Ordering::SeqCst);
                    Msg::Loaded(42)
                });
            }
            Msg::Loaded(value) => self.loaded = Some(value),
            Msg::Boom => return Task::run(|| -> Msg { panic!("task blew up") }),
            Msg::Focused(key) => self.focus_events.push(format!("focus {key}")),
            Msg::Blurred(key) => self.focus_events.push(format!("blur {key}")),
            Msg::ToggleSecond => self.second_visible = !self.second_visible,
            Msg::Pressed(_) => {}
        }
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let text_of = |value: Value| match value {
            Value::Text(text) => text,
            other => format!("{other:?}"),
        };
        let field = |key: &str| {
            Element::new(key, Role::TextInput)
                .named(key.to_owned())
                .on_focus(Msg::Focused(key.to_owned()))
                .on_blur(Msg::Blurred(key.to_owned()))
        };
        let mut root = Element::container("root").with_children([
            Element::text("count", format!("Count: {}", self.count)),
            Element::new("inc", Role::Button)
                .on_press(Msg::Inc)
                .child(Element::text("inc_label", "+")),
            Element::new("dec", Role::Button)
                .state(State {
                    disabled: self.count == 0,
                    ..State::default()
                })
                .on_press(Msg::Pressed("dec".into()))
                .child(Element::text("dec_label", "-")),
            Element::new("name", Role::TextInput)
                .named("Name")
                .on_change(move |value| Msg::Rename(text_of(value)))
                .on_submit(|text| Msg::Rename(format!("{text}!"))),
            Element::new("volume", Role::Slider)
                .named("Volume")
                .state(State {
                    value: Some(Value::Number(self.volume)),
                    ..State::default()
                })
                .on_change(|value| match value {
                    Value::Number(number) => Msg::Volume(number),
                    Value::Text(_) | _ => Msg::Volume(0.0),
                }),
            Element::new("load", Role::Button)
                .on_press(Msg::Load)
                .child(Element::text("load_label", "Load")),
            Element::new("boom", Role::Button)
                .on_press(Msg::Boom)
                .child(Element::text("boom_label", "Boom")),
            Element::new("flag", Role::Checkbox).named("Flag").state(State {
                checked: Some(CheckState::Off),
                ..State::default()
            }),
            field("first"),
        ]);
        if self.second_visible {
            root = root.child(field("second"));
        }
        root
    }
}

pub(crate) fn key(name: &str) -> NodeKey {
    NodeKey::new(name)
}

pub(crate) fn label_text(runtime: &Runtime<Demo>) -> String {
    match runtime.node().find(&key("count")).map(|node| &node.kind) {
        Some(zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(text))) => text.clone(),
        other => panic!("count label is {other:?}"),
    }
}
