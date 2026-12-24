//! `window` requests that name one of several windows.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Task, ViewCx, WindowSpec};
use zelazo_ir::WindowId;
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;

const TOOLS: WindowId = WindowId(1);

struct Paint {
    tools: bool,
}

impl App for Paint {
    type Msg = WindowId;

    fn update(&mut self, closed: WindowId) -> Task<WindowId> {
        self.tools &= closed != TOOLS;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<WindowId> {
        Element::container("canvas")
    }

    fn windows(&self) -> Vec<WindowSpec> {
        let tools = self.tools.then(|| WindowSpec::new(TOOLS, "Tools", 200, 120));
        tools.into_iter().collect()
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<WindowId> {
        Element::container("tools")
    }

    fn window_closed(&self, id: WindowId) -> Option<WindowId> {
        Some(id)
    }
}

fn session() -> Session<Paint> {
    Session::new(Server::new(Harness::new(Paint { tools: true }).size(320, 200)))
}

fn window(session: &mut Session<Paint>, params: &Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": "window", "params": params}).to_string();
    serde_json::from_str(&session.request(&line).expect("an answer")).expect("JSON")
}

#[test]
fn a_window_asked_to_close_is_the_one_named() {
    for close in ["close", "ask_close"] {
        let mut session = session();
        let answer = window(&mut session, &json!({"window": 1, close: true}));
        assert_eq!(answer["result"]["width"], 200, "{answer}");
        assert!(!session.harness().app().tools, "{close}");
        assert!(!session.close_requested, "the main window stays");
    }
    let mut session = session();
    window(&mut session, &json!({"window": 0, "close": true}));
    assert!(session.close_requested && session.harness().app().tools);
}

#[test]
fn a_window_that_is_not_open_is_refused_and_nothing_is_done() {
    let mut session = session();
    let answer = window(&mut session, &json!({"window": 7, "close": true, "still": true}));
    assert_eq!(
        answer.pointer("/error/data"),
        Some(&json!({"kind": "no_window", "windows": [0, 1]}))
    );
    assert!(!session.close_requested && !session.harness().runtime().is_still());
}
