use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

use serde_json::{Value, json};

fn spawn(args: &[&str]) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_settings"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn settings")
}

fn ask(child: &mut std::process::Child, reader: &mut impl BufRead, id: u32, method: &str, params: &Value) -> Value {
    let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    let stdin = child.stdin.as_mut().expect("stdin");
    writeln!(stdin, "{request}").expect("write");
    let mut line = String::new();
    reader.read_line(&mut line).expect("read");
    serde_json::from_str(&line).expect("json response")
}

#[test]
fn stdio_session_drives_the_app_over_pipes() {
    let mut child = spawn(&["--stdio", "--window", "480x360"]);
    let mut reader = BufReader::new(child.stdout.take().expect("stdout"));

    let hello = ask(&mut child, &mut reader, 1, "hello", &json!({}));
    assert_eq!(hello["result"]["protocol_format"], 1);

    let tree = ask(&mut child, &mut reader, 2, "tree", &json!({}));
    assert!(tree["result"]["nodes"].as_array().is_some_and(|n| !n.is_empty()));

    let shot = ask(&mut child, &mut reader, 3, "screenshot", &json!({}));
    assert_eq!(shot["result"]["mime"], "image/png");
    assert_eq!(shot["result"]["width"], 480);

    let missing = ask(
        &mut child,
        &mut reader,
        4,
        "input",
        &json!({"target": {"key": "no-such"}, "action": "click"}),
    );
    assert_eq!(missing["error"]["code"], -32001);

    let screens = ask(&mut child, &mut reader, 5, "screens", &json!({}));
    let listed = screens
        .pointer("/result/list")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert_eq!(listed, 9);

    drop(child.stdin.take());
    assert!(child.wait().expect("wait").success());
}

#[test]
fn a_recorded_log_replayed_into_a_fresh_process_reproduces_the_screen() {
    let mut first = spawn(&["--stdio"]);
    let mut first_out = BufReader::new(first.stdout.take().expect("stdout"));
    ask(
        &mut first,
        &mut first_out,
        1,
        "input",
        &json!({"action": "click", "target": {"key": "nav-appearance"}}),
    );
    ask(
        &mut first,
        &mut first_out,
        2,
        "input",
        &json!({"action": "click", "target": {"key": "theme-1"}}),
    );
    let log = ask(&mut first, &mut first_out, 3, "record", &json!({}));
    let log = log.get("result").cloned().expect("a recorded log");
    let expected = ask(&mut first, &mut first_out, 4, "tree", &json!({}));
    drop(first.stdin.take());
    assert!(first.wait().expect("wait").success());

    let mut second = spawn(&["--stdio"]);
    let mut second_out = BufReader::new(second.stdout.take().expect("stdout"));
    let replayed = ask(&mut second, &mut second_out, 1, "replay", &json!({"log": log}));
    assert_eq!(replayed.pointer("/result/applied"), Some(&json!(2)));
    let actual = ask(&mut second, &mut second_out, 2, "tree", &json!({}));
    assert_eq!(content(&actual), content(&expected));

    let broken = ask(
        &mut second,
        &mut second_out,
        3,
        "replay",
        &json!({"log": {"format": 99, "entries": []}}),
    );
    assert_eq!(broken.pointer("/error/data/kind"), Some(&json!("invalid_log")));
    drop(second.stdin.take());
    assert!(second.wait().expect("wait").success());
}

/// The application-derived part of a tree: the UI store (focus, hover) is not part of a message log.
fn content(tree: &Value) -> Vec<(Value, Value, Value)> {
    let nodes = tree
        .pointer("/result/nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    nodes
        .iter()
        .map(|n| {
            (
                n.get("key").cloned().unwrap_or_default(),
                n.get("text").cloned().unwrap_or_default(),
                n.get("state").cloned().unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
fn a_replay_in_a_window_keeps_the_window_s_harness() {
    use zelazo_example_settings::Settings;
    use zelazo_protocol::Server;
    use zelazo_test::{Harness, Raster};

    let mut harness = Harness::new(Settings::default()).size(720, 480).scale(2.0);
    harness.set_raster(Raster::OnDemand);
    harness.window_stats_mut().presented_frames = 7;
    let mut server = Server::new(harness).with_replay(Settings::default);
    let ask = |server: &mut Server<Settings>, line: &str| -> serde_json::Value {
        serde_json::from_str(&server.handle_line(line).expect("an answer")).expect("JSON")
    };
    ask(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"input","params":{"action":"click","target":{"key":"nav-about"}}}"#,
    );
    let log = ask(&mut server, r#"{"jsonrpc":"2.0","id":2,"method":"record"}"#)["result"].clone();
    let replay = serde_json::json!({"jsonrpc":"2.0","id":3,"method":"replay","params":{"log": log}}).to_string();
    assert_eq!(ask(&mut server, &replay)["result"]["applied"], 1);
    let harness = server.harness();
    assert_eq!(
        harness.scale_factor().to_bits(),
        2.0_f32.to_bits(),
        "the display scale stays"
    );
    assert_eq!(
        harness.window_stats().map(|stats| stats.presented_frames),
        Some(7),
        "so do the window's counters"
    );
    assert_eq!(harness.app().page, zelazo_example_settings::Page::About);
}
