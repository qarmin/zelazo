//! `window` requests that name one of several windows.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Task, ViewCx, WindowSpec};
use zelazo_ir::{LayoutStyle, WindowId};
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

    fn view(&self, cx: &ViewCx) -> Element<WindowId> {
        pair(cx, "canvas")
    }

    fn windows(&self) -> Vec<WindowSpec> {
        let tools = self.tools.then(|| WindowSpec::new(TOOLS, "Tools", 200, 120));
        tools.into_iter().collect()
    }

    fn window_view(&self, _: WindowId, cx: &ViewCx) -> Element<WindowId> {
        pair(cx, "tools")
    }

    fn window_closed(&self, id: WindowId) -> Option<WindowId> {
        Some(id)
    }
}

/// A row of two texts, named after the window.
fn pair(cx: &ViewCx, key: &str) -> Element<WindowId> {
    Element::container(key)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            ..LayoutStyle::default()
        })
        .child(Element::text(format!("{key}-first"), "First"))
        .child(Element::text(format!("{key}-second"), "Second"))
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

#[test]
fn each_request_of_a_batch_is_about_its_own_window() {
    let mut session = session();
    let batch = json!([
        {"id": 1, "method": "window", "params": {"window": 1}},
        {"id": 2, "method": "window"},
        {"id": 3, "method": "tree", "params": {"window": 1}},
        [{"id": 4, "method": "window"}],
    ]);
    let answer = session.request(&batch.to_string()).expect("an answer");
    let answers: Vec<Value> = serde_json::from_str(&answer).expect("JSON");
    let widths: Vec<_> = answers
        .iter()
        .map(|answer| answer["result"]["width"].as_u64())
        .collect();
    assert_eq!(widths, [Some(200), Some(320), None, None], "{answer}");
    assert_eq!(answers[2]["result"]["nodes"][0]["key"], "tools");
    assert_eq!(answers[3]["error"]["code"], zelazo_protocol::INVALID_REQUEST);
}

#[test]
fn the_direction_turns_every_window_and_back() {
    let mut session = session();
    let from_right = |session: &mut Session<Paint>| {
        [(WindowId::MAIN, "canvas"), (TOOLS, "tools")].map(|(id, key)| {
            let ui = session.harness_mut();
            assert!(ui.select_window(id));
            let [first, second] = ["first", "second"].map(|part| ui.rect(format!("{key}-{part}").as_str()).unwrap());
            first.x > second.x
        })
    };
    assert_eq!(from_right(&mut session), [false, false]);
    let answer = window(&mut session, &json!({"direction": "rtl"}));
    assert_eq!(answer["result"]["direction"], "rtl", "{answer}");
    assert_eq!(from_right(&mut session), [true, true]);
    window(&mut session, &json!({"direction": "ltr"}));
    assert_eq!(from_right(&mut session), [false, false]);
}
