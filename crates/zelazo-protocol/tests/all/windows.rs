//! `params.window` picks the window a request is about; `hello` lists the open windows.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Task, ViewCx, WindowSpec};
use zelazo_ir::{Role, WindowId};
use zelazo_protocol::Server;
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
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
    }

    fn windows(&self) -> Vec<WindowSpec> {
        self.tools_open
            .then(|| WindowSpec::new(WindowId(1), "Tools", 200, 120))
            .into_iter()
            .collect()
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<Msg> {
        Element::container("tools").child(Element::new("add", Role::Button).named("Add").on_press(Msg::Add))
    }
}

fn rpc(server: &mut Server<Paint>, method: &str, params: &Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON")
}

fn keys(tree: &Value) -> Vec<String> {
    tree.pointer("/result/nodes")
        .and_then(Value::as_array)
        .map_or_default(|nodes| {
            nodes
                .iter()
                .filter_map(|node| node["key"].as_str().map(str::to_owned))
                .collect()
        })
}

#[test]
fn a_request_with_a_window_is_about_that_window_and_hello_lists_them() {
    let mut server = Server::new(Harness::new(Paint::default()).size(300, 200));
    assert!(
        rpc(&mut server, "hello", &Value::Null)
            .pointer("/result/windows")
            .is_none(),
        "one window: as before"
    );
    rpc(
        &mut server,
        "input",
        &json!({"action": "click", "target": {"key": "open"}}),
    );
    let hello = rpc(&mut server, "hello", &Value::Null);
    assert_eq!(
        hello.pointer("/result/windows"),
        Some(&json!([
            {"id": 0, "title": "", "width": 300, "height": 200},
            {"id": 1, "title": "Tools", "width": 200, "height": 120}
        ]))
    );

    let clicked = rpc(
        &mut server,
        "input",
        &json!({"window": 1, "action": "click", "target": {"key": "add"}}),
    );
    assert!(clicked.get("error").is_none(), "{clicked}");
    assert!(keys(&rpc(&mut server, "tree", &json!({"window": 1}))).contains(&"add".to_owned()));
    let main = rpc(&mut server, "tree", &Value::Null);
    assert!(
        keys(&main).contains(&"open".to_owned()),
        "without a window: the main one"
    );
    let count = main
        .pointer("/result/nodes")
        .and_then(Value::as_array)
        .and_then(|nodes| nodes.iter().find(|node| node["key"] == "count"))
        .and_then(|node| node["text"].as_str());
    assert_eq!(count, Some("1 strokes"));

    let missing = rpc(&mut server, "tree", &json!({"window": 7}));
    assert_eq!(missing.pointer("/error/data/kind"), Some(&json!("no_window")));
    assert_eq!(missing.pointer("/error/data/windows"), Some(&json!([0, 1])));
}
