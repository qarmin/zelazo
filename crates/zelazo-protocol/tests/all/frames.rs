//! `frames` and `screenshot` of a frame kept from before.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_protocol::{INVALID_PARAMS, Server};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, label};

#[derive(Default)]
struct Counter(u32);

impl App for Counter {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.0 += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let count = label("count", self.0.to_string());
        column(cx, "page", Space::Md, [count, button(cx, "add", "Add").on_press(())])
    }
}

fn picture(server: &mut Server<Counter>, params: Value) -> Value {
    let shot = server.call("screenshot", params).expect("a picture");
    shot.get("data_base64").cloned().expect("a PNG")
}

#[test]
fn a_frame_that_is_gone_is_listed_and_drawn_again() {
    let mut server = Server::new(Harness::new(Counter::default()).size(200, 160));
    let none = server.call("frames", Value::Null).expect("frames");
    assert_eq!(none, json!({"keep": 0, "frames": []}));

    let kept = server.call("frames", json!({"keep": 50})).expect("frames");
    assert_eq!(
        (&kept["keep"], kept["frames"].as_array().map(Vec::len)),
        (&json!(50), Some(1))
    );
    let before = picture(&mut server, Value::Null);
    let count = json!({"x": 0, "y": 0, "width": 40, "height": 30});
    let count_before = picture(&mut server, json!({"region": count}));
    server
        .call("input", json!({"action": "click", "target": {"key": "add"}}))
        .expect("a click");

    let kept = server.call("frames", Value::Null).expect("frames");
    let first = kept["frames"][0]["number"].clone();
    let changed = kept["frames"].as_array().expect("frames").iter().any(|frame| {
        let changed = frame["changed"].as_array();
        changed.is_some_and(|changed| changed.contains(&json!("count")))
    });
    assert!(changed, "{kept}");
    assert_ne!(picture(&mut server, Value::Null), before);
    assert_eq!(picture(&mut server, json!({"frame": first})), before);
    assert_eq!(
        picture(&mut server, json!({"frame": first, "region": count})),
        count_before
    );
}

#[test]
fn a_kept_frame_that_is_not_there_or_has_no_nodes_is_refused() {
    let mut server = Server::new(Harness::new(Counter::default()).size(200, 160));
    let error = server
        .call("screenshot", json!({"frame": 7}))
        .expect_err("nothing is kept");
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(error.message, "no kept frame 7; kept: none");
    let target = json!({"frame": 1, "target": {"key": "add"}});
    let error = server.call("screenshot", target).expect_err("a target");
    assert!(error.message.contains("`region`"), "{}", error.message);
}
