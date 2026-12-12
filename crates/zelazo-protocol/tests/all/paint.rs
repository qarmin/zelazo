//! The colors of a frame through the protocol: `tree` and `diff` with `paint` show a transition on its way.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Effects, LayoutStyle, Size, Style};
use zelazo_protocol::Server;
use zelazo_test::Harness;

struct Button;

impl App for Button {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let button = Element::container("smooth")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(80.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.accent".into()),
                effects: Effects {
                    motion: Some("motion.quick".into()),
                    ..Effects::default()
                }
                .into(),
                ..Style::default()
            })
            .on_press(());
        Element::container("root").child(button)
    }
}

fn result(server: &mut Server<Button>, method: &str, params: &Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    let answer: Value = serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON");
    assert!(answer.get("error").is_none(), "{method} failed: {answer}");
    answer.get("result").cloned().expect("a result")
}

fn fill(tree: &Value) -> String {
    tree.get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|node| node.get("key").and_then(Value::as_str) == Some("smooth"))
        .and_then(|node| node.pointer("/paint/fill"))
        .and_then(Value::as_str)
        .expect("the fill of the button")
        .to_owned()
}

#[test]
fn a_transition_is_followed_step_by_step_in_the_colors_of_the_tree() {
    let mut server = Server::new(Harness::new(Button).size(200, 40));
    let plain = result(&mut server, "tree", &Value::Null);
    assert!(plain["nodes"][0].get("paint").is_none(), "only when asked for");
    let rest = result(&mut server, "tree", &json!({"paint": true}));
    assert_eq!(fill(&rest), "#4f8cff");

    result(
        &mut server,
        "input",
        &json!({"action": "hover", "target": {"key": "smooth"}}),
    );
    result(&mut server, "clock", &json!({"advance_ms": 40}));
    let unseen = result(&mut server, "diff", &json!({"before": rest}));
    let lines = |answer: &Value| -> Vec<String> {
        answer["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    assert!(
        !lines(&unseen).iter().any(|line| line.contains("fill")),
        "colors are left out unless asked for: {unseen}"
    );
    let middle = result(&mut server, "tree", &json!({"paint": true}));
    let on_its_way = fill(&middle);
    assert!(on_its_way != "#4f8cff" && on_its_way != "#6a9cff", "{on_its_way}");
    let step = result(&mut server, "diff", &json!({"before": rest, "paint": true}));
    assert_eq!(
        lines(&step),
        [format!("group (smooth): fill \"#4f8cff\" -> \"{on_its_way}\"")]
    );

    result(&mut server, "clock", &json!({"advance_ms": 1000}));
    let end = result(&mut server, "diff", &json!({"paint": true}));
    assert_eq!(
        lines(&end),
        [format!("group (smooth): fill \"{on_its_way}\" -> \"#6a9cff\"")]
    );
}

#[test]
fn sample_is_the_tape_of_an_animation_in_one_call() {
    let mut server = Server::new(Harness::new(Button).size(200, 40));
    let tape = result(
        &mut server,
        "sample",
        &json!({"input": {"action": "hover", "target": {"key": "smooth"}}, "at_ms": [0, 40, 80, 1000, 1100]}),
    );
    let steps = tape.get("steps").and_then(Value::as_array).expect("steps");
    let said: Vec<(u64, usize, bool)> = steps
        .iter()
        .map(|step| {
            (
                step.get("at_ms").and_then(Value::as_u64).expect("a moment"),
                step.get("lines").and_then(Value::as_array).map_or(0, Vec::len),
                step.get("animating").and_then(Value::as_bool).expect("a flag"),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            (0, 0, true),
            (40, 1, true),
            (80, 1, true),
            (1000, 1, false),
            (1100, 0, false)
        ],
        "it starts where it was, moves, arrives and rests: {tape}"
    );
    let last = steps
        .get(3)
        .and_then(|step| step.pointer("/lines/0"))
        .and_then(Value::as_str)
        .expect("the last change");
    assert!(last.ends_with("-> \"#6a9cff\""), "{last}");
    assert_eq!(
        result(&mut server, "diff", &json!({"paint": true})).get("lines"),
        Some(&json!([]))
    );

    let line = json!({"jsonrpc": "2.0", "id": 1, "method": "sample", "params": {"at_ms": [5, 5]}}).to_string();
    let refused: Value = serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON");
    assert_eq!(refused.pointer("/error/code"), Some(&json!(-32602)));
}

#[test]
fn sample_with_tape_gives_the_animation_as_numbers_of_the_nodes_that_moved() {
    let mut server = Server::new(Harness::new(Button).size(200, 40));
    let sampled = result(
        &mut server,
        "sample",
        &json!({"input": {"action": "hover", "target": {"key": "smooth"}}, "at_ms": [0, 40, 80, 1000], "tape": true}),
    );
    let tape: zelazo_test::Tape =
        serde_json::from_value(sampled.get("tape").cloned().expect("a tape")).expect("a tape");
    let moved: Vec<&str> = tape.tracks.iter().map(|track| track.path.as_str()).collect();
    assert_eq!(moved, ["root/smooth"], "{tape:#?}");
    assert_eq!(tape.at_ms, [0, 40, 80, 1000]);
    assert_eq!(tape.settled_ms(), Some(1000), "the last moment it changed");
    let plain = result(&mut server, "sample", &json!({"at_ms": [0]}));
    assert_eq!(plain.get("tape"), None, "only when asked for");
}

#[test]
fn sample_with_strip_pictures_what_moved_at_rest_and_at_each_moment_it_changed() {
    let dir = std::env::temp_dir().join(format!("zelazo-strip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("hover.png");
    let mut server = Server::new(Harness::new(Button).size(200, 40));
    let sampled = result(
        &mut server,
        "sample",
        &json!({"input": {"action": "hover", "target": {"key": "smooth"}}, "at_ms": [0, 40, 80, 1000],
                "strip": path.to_string_lossy()}),
    );
    assert_eq!(sampled.get("tape"), None, "a strip without the tape");
    let strip = zelazo_raster_cpu::Frame::from_png(&std::fs::read(&path).unwrap()).unwrap();
    // The button and 6 px around it, four pictures (at rest, 40, 80 and 1000 ms; 0 ms is the rest again) in a row.
    assert_eq!((strip.width(), strip.height()), (6 + 4 * (86 + 6), 6 + 36 + 3 + 2 + 6));
    let still = dir.join("still.png");
    result(
        &mut server,
        "sample",
        &json!({"at_ms": [0, 16], "strip": still.to_string_lossy()}),
    );
    assert!(!still.exists(), "nothing moved, nothing to picture");
    std::fs::remove_dir_all(&dir).unwrap();
}
