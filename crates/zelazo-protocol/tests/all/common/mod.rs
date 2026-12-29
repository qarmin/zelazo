use serde_json::{Value, json};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, checkbox, column, text_input};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Name(String),
    Agree(bool),
    Save,
    Load,
    Loaded(u32),
}

#[derive(Default)]
pub struct Form {
    pub name: String,
    pub agree: bool,
    pub saved: u32,
    pub loaded: Option<u32>,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Agree(value) => self.agree = value,
            Msg::Save => self.saved += 1,
            Msg::Load => return Task::run(|| Msg::Loaded(5)),
            Msg::Loaded(value) => self.loaded = Some(value),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Imię", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
                checkbox(cx, "agree", "Zgoda", self.agree).on_toggle(Msg::Agree),
                button(cx, "save", "Zapisz").on_press(Msg::Save),
                button(cx, "load", "Wczytaj").secondary().on_press(Msg::Load),
                button(cx, "locked", "Zablokowany").disabled(true).on_press(Msg::Save),
            ],
        )
    }
}

pub fn server() -> Server<Form> {
    Server::new(Harness::new(Form::default()).size(320, 240))
}

#[expect(clippy::needless_pass_by_value, reason = "call sites pass json! literals")]
pub fn rpc<A: App>(server: &mut Server<A>, method: &str, params: Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    let answer = server.handle_line(&line).expect("a request with an id is answered");
    serde_json::from_str(&answer).expect("the answer is JSON")
}

pub fn result<A: App>(server: &mut Server<A>, method: &str, params: Value) -> Value {
    let answer = rpc(server, method, params);
    assert!(answer.get("error").is_none(), "{method} failed: {answer}");
    answer.get("result").cloned().expect("a result")
}

pub fn error_code(answer: &Value) -> i64 {
    answer.pointer("/error/code").and_then(Value::as_i64).expect("an error")
}
