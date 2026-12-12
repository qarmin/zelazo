//! Windows besides the main one: the application lists them, every window has a view of its own built from the one
//! state and UI state of its own, and the messages of every window go through the one `update` and log.

use zelazo_app::{App, Element, EventData, Runtime, Task, ViewCx, WindowSpec};
use zelazo_ir::{NodeKey, Role, WindowId};

const TOOLS: WindowId = WindowId(1);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Close,
    Add,
}

#[derive(Default)]
struct Paint {
    tools_open: bool,
    strokes: u32,
}

impl App for Paint {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => self.tools_open = true,
            Msg::Close => self.tools_open = false,
            Msg::Add => self.strokes += 1,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("canvas")
            .child(
                Element::new("open", Role::Button)
                    .named("Open tools")
                    .on_press(Msg::Open),
            )
            .child(Element::text("count", format!("{} strokes", self.strokes)))
            .child(
                Element::new("name", Role::TextInput)
                    .named("Name")
                    .on_submit(|_| Msg::Add),
            )
    }

    fn windows(&self) -> Vec<WindowSpec> {
        if self.tools_open {
            vec![WindowSpec::new(TOOLS, "Tools", 200, 300)]
        } else {
            Vec::new()
        }
    }

    fn window_view(&self, id: WindowId, _: &ViewCx) -> Element<Msg> {
        assert_eq!(id, TOOLS);
        Element::container("tools")
            .child(Element::new("add", Role::Button).named("Add").on_press(Msg::Add))
            .child(Element::text("count", format!("{} strokes", self.strokes)))
    }

    fn window_closed(&self, _: WindowId) -> Option<Msg> {
        Some(Msg::Close)
    }
}

fn key(key: &str) -> NodeKey {
    NodeKey::new(key)
}

fn text(runtime: &Runtime<Paint>, key: &str) -> Option<String> {
    runtime
        .node()
        .find(&NodeKey::new(key))
        .and_then(|node| match &node.kind {
            zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(text)) => Some(text.clone()),
            _ => None,
        })
}

#[test]
fn a_window_the_application_lists_opens_with_a_view_of_its_own_and_closes_when_it_stops() {
    let mut runtime = Runtime::with_inline_executor(Paint::default());
    assert_eq!(runtime.windows(), [WindowId::MAIN]);
    runtime.dispatch(&key("open"), &EventData::Press).unwrap();
    assert_eq!(runtime.windows(), [WindowId::MAIN, TOOLS]);
    assert_eq!(
        runtime.window_spec(TOOLS).map(|spec| spec.title.as_str()),
        Some("Tools")
    );
    let document = runtime.document();
    assert_eq!(document.windows.len(), 2);
    assert_eq!(document.windows[1].root.key.as_str(), "tools");
    let problems = zelazo_ir::validate(&document);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        runtime.active_window(),
        WindowId::MAIN,
        "opening a window does not make it active"
    );
    assert!(runtime.node().find(&key("add")).is_none());

    assert!(runtime.select_window(TOOLS));
    runtime.dispatch(&key("add"), &EventData::Press).unwrap();
    assert_eq!(text(&runtime, "count").as_deref(), Some("1 strokes"));
    assert!(runtime.select_window(WindowId::MAIN));
    assert_eq!(
        text(&runtime, "count").as_deref(),
        Some("1 strokes"),
        "a message from one window builds every window again"
    );

    assert!(runtime.select_window(TOOLS));
    assert!(runtime.close_window(TOOLS));
    assert_eq!(runtime.windows(), [WindowId::MAIN]);
    assert_eq!(
        runtime.active_window(),
        WindowId::MAIN,
        "the active window closed: the main one is active"
    );
    assert!(!runtime.select_window(TOOLS));
}

#[test]
fn every_window_keeps_its_own_focus() {
    let mut runtime = Runtime::with_inline_executor(Paint {
        tools_open: true,
        strokes: 0,
    });
    runtime.focus(&key("name")).unwrap();
    runtime.select_window(TOOLS);
    assert_eq!(runtime.ui().focus, None);
    runtime.send(Msg::Add);
    runtime.select_window(WindowId::MAIN);
    assert_eq!(
        runtime.ui().focus,
        Some(key("name")),
        "kept while another window was built and active"
    );
}

#[test]
fn a_log_with_messages_from_every_window_replays_into_the_same_windows() {
    let mut runtime = Runtime::with_inline_executor(Paint::default());
    runtime.dispatch(&key("open"), &EventData::Press).unwrap();
    runtime.select_window(TOOLS);
    runtime.dispatch(&key("add"), &EventData::Press).unwrap();
    runtime.dispatch(&key("add"), &EventData::Press).unwrap();
    let replayed = Runtime::replay(Paint::default(), runtime.log());
    assert_eq!(replayed.windows(), [WindowId::MAIN, TOOLS]);
    assert_eq!(replayed.app().strokes, 2);
}
