//! `tray`: an agent reads the menu of the tray and presses its items by key.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Task, Tray, TrayItem, ViewCx};
use zelazo_protocol::Server;
use zelazo_test::Harness;

struct Timer {
    running: bool,
}

impl App for Timer {
    type Msg = bool;

    fn update(&mut self, running: bool) -> Task<bool> {
        self.running = running;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        Element::text("state", if self.running { "Running" } else { "Stopped" })
    }

    fn tray(&self) -> Option<Tray<bool>> {
        Some(Tray::new("Timer").items([
            TrayItem::action("start", "Start", true),
            if self.running {
                TrayItem::action("stop", "Stop", false)
            } else {
                TrayItem::action("stop", "Stop", false).disabled()
            },
        ]))
    }
}

fn call(server: &mut Server<Timer>, params: &Value) -> Value {
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tray", "params": params});
    server
        .handle_request(&request)
        .expect("an answer to a request with an id")
}

#[test]
fn an_item_is_pressed_by_its_key_and_the_answer_is_the_tray_after_it() {
    let mut server = Server::new(Harness::new(Timer { running: false }));
    let refused = call(&mut server, &json!({"press": {"item": "stop"}}));
    assert_eq!(refused["error"]["data"]["kind"], "tray", "{refused}");
    let answer = call(&mut server, &json!({"press": {"item": "start"}}));
    assert_eq!(
        answer["result"]["tray"],
        json!({"tooltip": "Timer", "clickable": false, "items": [
            {"action": {"key": "start", "label": "Start", "enabled": true}},
            {"action": {"key": "stop", "label": "Stop", "enabled": true}},
        ]})
    );
    assert!(server.harness().app().running);
}
