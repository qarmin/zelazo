//! `sample` of an animation the application drives itself with timers, cut to one node of a busy screen.

use std::time::Duration;

use serde_json::{Value, json};
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_test::Harness;

/// Two counters stepped by the same timer, started by a press: a spinner and a clock beside it.
#[derive(Default)]
struct Ticking {
    ticks: u32,
}

const FRAME: Duration = Duration::from_millis(100);

impl App for Ticking {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.ticks += 1;
        Task::after(FRAME, ())
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("root").on_press(()).with_children([
            Element::container("spinner").child(Element::text("spinner-turn", format!("turn {}", self.ticks % 4))),
            Element::text("clock", format!("{} ms", self.ticks * 100)),
        ])
    }
}

fn steps(server: &mut Server<Ticking>, params: &Value) -> Vec<Value> {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": "sample", "params": params}).to_string();
    let answer: Value = serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON");
    answer
        .pointer("/result/steps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| panic!("a tape: {answer}"))
}

fn lines(step: &Value) -> Vec<&str> {
    step["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn a_tape_within_one_node_leaves_out_the_rest_and_shows_the_timer_that_drives_it() {
    let mut server = Server::new(Harness::new(Ticking::default()).size(200, 100));
    let start = json!({"action": "click", "target": {"key": "root"}});
    let whole = steps(&mut server, &json!({"input": start, "at_ms": [100]}));
    assert!(
        lines(&whole[0]).iter().any(|line| line.contains("(clock)")),
        "the clock as well: {whole:?}"
    );

    let tape = steps(
        &mut server,
        &json!({"at_ms": [0, 100, 150], "within": {"key": "spinner"}}),
    );
    assert!(lines(&tape[0]).is_empty());
    assert_eq!(
        lines(&tape[1]),
        ["label \"turn 3\" (spinner-turn): text \"turn 2\" -> \"turn 3\""]
    );
    assert!(lines(&tape[2]).is_empty());
    assert_eq!(tape[1]["animating"], json!(false), "no transition of the style runs");
    assert_eq!(
        tape[1]["timer_in_ms"],
        json!(100),
        "the next frame the application asked for"
    );
    assert_eq!(tape[2]["timer_in_ms"], json!(50));
}
