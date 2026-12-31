//! `slow_frames`: which message, view or stage held the window, without a debugger or a set-up.

use std::time::Duration;

use serde_json::json;
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_protocol::Server;
use zelazo_test::Harness;

use crate::common::{result, rpc};

#[derive(Default)]
struct Loader {
    loaded: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Load,
}

impl App for Loader {
    type Msg = Msg;

    fn update(&mut self, Msg::Load: Msg) -> Task<Msg> {
        std::thread::sleep(Duration::from_millis(300));
        self.loaded = true;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let name = if self.loaded { "Loaded" } else { "Load" };
        Element::container("root").child(Element::new("load", Role::Button).named(name).on_press(Msg::Load))
    }
}

#[test]
fn a_press_that_loads_in_update_is_named_with_its_time_and_what_to_do() {
    let mut server = Server::new(Harness::new(Loader::default()).size(300, 200));
    result(&mut server, "tree", json!({}));
    let anew = result(&mut server, "slow_frames", json!({"anew": true, "budget_ms": 250}));
    assert_eq!(
        (&anew["frames"], &anew["budget_us"]),
        (&json!(0), &json!(250_000)),
        "{anew}"
    );
    let click = json!({"action": "click", "target": {"key": "load"}});
    result(&mut server, "input", click);

    let told = result(&mut server, "slow_frames", json!({}));
    assert_eq!(told["over_budget"], json!(1), "{told}");
    let slow = &told["slowest"][0];
    assert_eq!(slow["blame"], json!("update"), "{told}");
    assert_eq!(slow["slowest_update"]["message"], json!("Load"));
    assert!(slow["slowest_update"]["us"].as_u64().unwrap() >= 300_000, "{told}");
    let line = told["lines"][0].as_str().unwrap();
    assert!(line.contains("in `update` for Load (Press of `load`)"), "{line}");
    assert!(line.contains("Task::run"), "{line}");
    let refused = rpc(&mut server, "slow_frames", json!({"budget": 5}));
    assert!(refused["error"].is_object(), "{refused}");
}
