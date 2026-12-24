//! `tree` with `outline`, over JSON-RPC and MCP, and `type_text` into what has the focus.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_protocol::{McpServer, NO_SUCH_NODE, Server};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, checkbox, column, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Named(String),
    Agreed(bool),
}

#[derive(Default)]
struct Form {
    name: String,
    agreed: bool,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Named(name) => self.name = name,
            Msg::Agreed(agreed) => self.agreed = agreed,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let name = text_input(cx, "name", "Name", self.name.clone())
            .build()
            .on_input(Msg::Named);
        let agree = checkbox(cx, "agree", "I agree", self.agreed).on_toggle(Msg::Agreed);
        column(cx, "form", Space::Md, [name, agree])
    }
}

fn server() -> Server<Form> {
    Server::new(Harness::new(Form::default()).size(300, 200))
}

fn lines(answer: &Value) -> Vec<&str> {
    let lines = answer["lines"].as_array().expect("lines");
    lines.iter().filter_map(Value::as_str).collect()
}

#[test]
fn an_outline_is_lines_and_takes_the_filters_of_the_tree() {
    let mut server = server();
    server
        .call(
            "input",
            json!({"action": "type_text", "target": {"key": "name"}, "text": "Ann"}),
        )
        .expect("typed");
    let whole = server.call("tree", json!({"outline": true})).expect("an outline");
    let whole = lines(&whole);
    assert!(
        whole
            .first()
            .is_some_and(|line| line.starts_with(r#"text_input "Name" (name) = "Ann" focused "#)),
        "{whole:?}"
    );
    assert!(
        whole
            .iter()
            .any(|line| line.starts_with(r#"checkbox "I agree" (agree) unchecked "#)),
        "{whole:?}"
    );
    let part = server
        .call("tree", json!({"outline": true, "within": {"key": "agree"}}))
        .expect("a part");
    assert_eq!(lines(&part).len(), 1, "{part}");
}

#[test]
fn an_outline_is_what_the_next_diff_starts_from() {
    let mut server = server();
    server.call("tree", json!({"outline": true})).expect("an outline");
    server
        .call("input", json!({"action": "click", "target": {"key": "agree"}}))
        .expect("pressed");
    let diff = server.call("diff", json!({"brief": true})).expect("a diff");
    assert_eq!(diff["baseline"], json!(false));
    assert!(
        lines(&diff).iter().any(|line| line.contains("(agree): state")),
        "{diff}"
    );
}

#[test]
fn a_tool_answers_an_outline_as_plain_text() {
    let mut mcp = McpServer::new(server());
    let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "zelazo_tree", "arguments": {"outline": true}}});
    let answer: Value = serde_json::from_str(&mcp.handle_line(&call.to_string()).expect("an answer")).expect("JSON");
    let text = answer["result"]["content"][0]["text"].as_str().expect("text");
    assert!(text.starts_with(r#"text_input "Name" (name)"#), "{text}");
    assert!(text.lines().count() >= 2, "{text}");
}

#[test]
fn text_without_a_target_goes_to_the_focus_and_is_refused_without_one() {
    let mut server = server();
    let typed = json!({"action": "type_text", "text": "Eve"});
    let refused = server.call("input", typed.clone()).expect_err("nothing has the focus");
    assert_eq!(refused.code, NO_SUCH_NODE);
    assert!(refused.message.contains("focused"), "{}", refused.message);
    server
        .call("input", json!({"action": "focus", "target": {"key": "name"}}))
        .expect("focused");
    server.call("input", typed).expect("typed");
    assert_eq!(server.harness().app().name, "Eve");
}
