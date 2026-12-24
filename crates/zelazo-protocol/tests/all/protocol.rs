use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use zelazo_protocol::{
    DISPATCH_ERROR, Endpoint, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, McpServer, NO_SUCH_NODE, PARSE_ERROR,
    serve_lines, serve_socket,
};
use zelazo_raster_cpu::{CpuRenderer, Frame, SavedScene};
use zelazo_test::{Harness, TreeDump};
use zelazo_text::SharedText;

use crate::common::{Form, error_code, result, rpc, server};

#[test]
fn hello_names_the_format_the_window_the_theme_and_the_methods() {
    let hello = result(&mut server(), "hello", Value::Null);
    assert_eq!(
        (
            hello["protocol_format"].clone(),
            hello["window"].clone(),
            hello["theme"].clone()
        ),
        (json!(1), json!([320, 240]), json!("dark"))
    );
    let methods: Vec<&str> = hello["methods"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(methods.contains(&"tree") && methods.contains(&"input") && methods.contains(&"screenshot"));
    assert!(!methods.contains(&"window"), "only a window answers it");
}

#[test]
fn the_tree_reads_back_into_the_typed_dump() {
    let tree: TreeDump = serde_json::from_value(result(&mut server(), "tree", Value::Null)).expect("a TreeDump");
    assert_eq!((tree.window.width, tree.window.height), (320, 240));
    let save = tree
        .nodes
        .iter()
        .find(|n| n.key.as_str() == "save")
        .expect("save button");
    assert!(save.interactive && save.focusable);
    assert_eq!(save.path, "root/save");
}

#[test]
fn input_actions_drive_the_application_and_report_the_message() {
    let mut s = server();
    let clicked = result(&mut s, "input", json!({"action": "click", "target": {"key": "save"}}));
    assert_eq!(clicked["messages"], json!(["Save"]));
    assert_eq!(s.harness().app().saved, 1);
    result(
        &mut s,
        "input",
        json!({"action": "type_text", "target": {"key": "name"}, "text": "Ola"}),
    );
    assert_eq!(s.harness().app().name, "Ola");
    let toggled = result(&mut s, "input", json!({"action": "click", "target": {"idx": [1]}}));
    assert_eq!(toggled["messages"], json!(["Agree(true)"]));
    let tab = result(
        &mut s,
        "input",
        json!({"action": "key", "key": "tab", "modifiers": {"shift": true}}),
    );
    assert!(
        tab["outcome"].as_str().is_some_and(|o| o.starts_with("focus_moved:")),
        "{tab}"
    );
    let label = s.harness_mut().rect("save-label").expect("label").center();
    let by_point = result(
        &mut s,
        "input",
        json!({"action": "click", "target": {"point": {"x": label.x, "y": label.y}}}),
    );
    assert_eq!(by_point["messages"], json!(["Save"]));
    result(&mut s, "input", json!({"action": "hover", "target": {"key": "save"}}));
    result(&mut s, "input", json!({"action": "pointer_leave"}));
    let tree: TreeDump = serde_json::from_value(result(&mut s, "tree", Value::Null)).expect("a TreeDump");
    assert!(
        tree.nodes
            .iter()
            .find(|n| n.key.as_str() == "agree")
            .is_some_and(|n| n.state.checked.is_some())
    );
}

#[test]
fn screenshots_are_base64_pngs_of_the_window_a_node_or_a_region() {
    let mut s = server();
    let decode = |value: &Value| {
        Frame::from_png(
            &STANDARD
                .decode(value["data_base64"].as_str().expect("data"))
                .expect("base64"),
        )
        .expect("a PNG")
    };
    let full = result(&mut s, "screenshot", Value::Null);
    assert_eq!(
        (full["mime"].clone(), full["width"].clone(), full["height"].clone()),
        (json!("image/png"), json!(320), json!(240))
    );
    assert_eq!((decode(&full).width(), decode(&full).height()), (320, 240));
    let node = result(&mut s, "screenshot", json!({"target": {"key": "save"}}));
    let rect = s.harness_mut().rect("save").expect("rect");
    assert!(
        (f32::from(u16::try_from(decode(&node).width()).expect("small")) - rect.width).abs() <= 1.0,
        "{rect:?}"
    );
    let region = result(
        &mut s,
        "screenshot",
        json!({"region": {"x": 10, "y": 20, "width": 30, "height": 40}}),
    );
    assert_eq!((decode(&region).width(), decode(&region).height()), (30, 40));
    let file = std::env::temp_dir().join(format!("zelazo-shot-{}.png", std::process::id()));
    let written = result(
        &mut s,
        "screenshot",
        json!({"target": {"key": "save"}, "path": file.to_str().expect("utf-8")}),
    );
    assert_eq!(written["data_base64"], json!(""));
    assert_eq!(written["path"], json!(file.to_str()));
    let on_disk = Frame::from_png(&std::fs::read(&file).expect("the file")).expect("a PNG");
    assert_eq!(on_disk.width(), decode(&node).width());
    std::fs::remove_file(&file).expect("removed");
}

#[test]
fn a_screenshot_of_one_node_saves_the_whole_frame_as_a_scene_that_draws_it_again() {
    let mut s = server();
    let file = std::env::temp_dir().join(format!("zelazo-scene-{}.json", std::process::id()));
    let params = json!({"target": {"key": "save"}, "scene": file.to_str().expect("utf-8")});
    result(&mut s, "screenshot", params);
    let scene = SavedScene::from_json(&std::fs::read_to_string(&file).expect("the file")).expect("a scene");
    std::fs::remove_file(&file).expect("removed");
    let drawn = CpuRenderer::new(SharedText::new())
        .render(&scene.list, scene.size.0, scene.size.1, scene.background, &scene.assets)
        .expect("a frame");
    let whole = result(&mut s, "screenshot", json!({}));
    let png = STANDARD
        .decode(whole["data_base64"].as_str().expect("a PNG"))
        .expect("base64");
    assert_eq!(drawn.frame, Frame::from_png(&png).expect("a PNG"));
    let nowhere = rpc(&mut s, "screenshot", json!({"scene": "/nowhere/scene.json"}));
    assert_eq!(nowhere["error"]["code"], json!(-32000), "{nowhere}");
}

#[test]
fn a_screenshot_through_the_protocol_is_byte_identical_to_one_taken_directly() {
    let mut via_protocol = server();
    result(
        &mut via_protocol,
        "input",
        json!({"action": "click", "target": {"key": "agree"}}),
    );
    let shot = result(&mut via_protocol, "screenshot", Value::Null);
    let mut direct = Harness::new(Form::default()).size(320, 240);
    direct.click("agree").expect("click");
    assert_eq!(
        shot["data_base64"].as_str().expect("data"),
        STANDARD.encode(direct.png().expect("png"))
    );
}

#[test]
fn clock_delivers_background_tasks() {
    let mut s = server();
    result(&mut s, "input", json!({"action": "click", "target": {"key": "load"}}));
    assert_eq!(s.harness().app().loaded, None);
    let clock = result(&mut s, "clock", json!({"advance_ms": 16}));
    assert_eq!(
        (clock["now_ms"].clone(), clock["applied_messages"].clone()),
        (json!(16), json!(1))
    );
    assert_eq!(s.harness().app().loaded, Some(5));
    assert_eq!(result(&mut s, "clock", Value::Null)["applied_messages"], json!(0));
}

#[test]
fn set_switches_themes_and_reports_a_broken_theme_file_with_its_diagnostics() {
    let mut s = server();
    result(&mut s, "set", json!({"theme": {"builtin": "light"}}));
    assert_eq!(result(&mut s, "hello", Value::Null)["theme"], json!("light"));
    result(
        &mut s,
        "set",
        json!({"theme": {"toml": "format = 1\nname = \"mine\"\nextends = \"dark\"\n[color]\naccent = \"#ff0000\"\n"}}),
    );
    assert_eq!(result(&mut s, "hello", Value::Null)["theme"], json!("mine"));
    let broken = rpc(
        &mut s,
        "set",
        json!({"theme": {"toml": "format = 1\nname = \"bad\"\nextends = \"dark\"\n[color]\naccent = \"red\"\n"}}),
    );
    assert_eq!(error_code(&broken), INVALID_PARAMS);
    assert_eq!(broken["error"]["data"]["kind"], json!("invalid_theme"));
    assert_eq!(broken["error"]["data"]["diagnostics"][0]["code"], json!("E-THEME-003"));
    assert_eq!(
        error_code(&rpc(&mut s, "set", json!({"theme": {"builtin": "sepia"}}))),
        INVALID_PARAMS
    );
    assert_eq!(error_code(&rpc(&mut s, "set", json!({}))), INVALID_PARAMS);

    result(&mut s, "set", json!({"theme": {"builtin": "system"}}));
    assert!(s.harness().runtime().follows_system_theme());
    result(&mut s, "set", json!({"theme": {"builtin": "system-accent"}}));
    assert!(s.harness().runtime().follows_system_theme());
    let folder = std::env::temp_dir().join(format!("zelazo-protocol-theme-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("pair.toml");
    std::fs::write(&path, "format = 1\nname = \"pair\"\n[light]\n[dark]\n").unwrap();
    result(&mut s, "set", json!({"theme": {"path": path.to_str().unwrap()}}));
    assert_eq!(result(&mut s, "hello", Value::Null)["theme"], json!("pair"));
    assert!(s.harness().runtime().follows_system_theme());
    std::fs::remove_dir_all(&folder).unwrap();
    let missing = rpc(&mut s, "set", json!({"theme": {"path": "/nowhere/theme.toml"}}));
    assert_eq!(missing["error"]["data"]["diagnostics"][0]["code"], json!("E-THEME-012"));
}

#[test]
fn the_log_lists_every_message_with_its_source_and_time() {
    let mut s = server();
    result(&mut s, "clock", json!({"advance_ms": 5}));
    result(&mut s, "input", json!({"action": "click", "target": {"key": "save"}}));
    let log = result(&mut s, "log", Value::Null);
    assert_eq!(log[0]["message"], json!("Save"));
    assert_eq!(log[0]["time_ms"], json!(5));
    assert!(
        log[0]["source"].as_str().is_some_and(|source| source.contains("Press")),
        "{log}"
    );
}

#[test]
fn the_log_after_a_message_holds_only_what_came_since() {
    let mut s = server();
    let save = json!({"action": "click", "target": {"key": "save"}});
    result(&mut s, "input", save.clone());
    let first = result(&mut s, "log", Value::Null)[0]["seq"].clone();
    assert_eq!(result(&mut s, "log", json!({"after": first})), json!([]));
    result(&mut s, "input", save);
    let since = result(&mut s, "log", json!({"after": first}));
    assert_eq!(since.as_array().map(Vec::len), Some(1), "{since}");
    assert!(since[0]["seq"].as_u64() > first.as_u64());
    assert_eq!(rpc(&mut s, "log", json!({"since": 1}))["error"]["code"], json!(-32602));
}

#[test]
fn errors_carry_json_rpc_codes_and_a_machine_readable_kind() {
    let mut s = server();
    let unknown = rpc(&mut s, "teleport", Value::Null);
    assert_eq!(
        (error_code(&unknown), unknown["error"]["data"]["kind"].clone()),
        (METHOD_NOT_FOUND, json!("method_not_found"))
    );
    assert!(
        unknown["error"]["data"]["methods"]
            .as_array()
            .is_some_and(|m| m.len() > 5),
        "the answer lists what exists"
    );
    let missing = rpc(&mut s, "input", json!({"action": "click", "target": {"key": "nope"}}));
    assert_eq!(
        (error_code(&missing), missing["error"]["data"]["kind"].clone()),
        (NO_SUCH_NODE, json!("no_such_node"))
    );
    let disabled = rpc(&mut s, "input", json!({"action": "click", "target": {"key": "locked"}}));
    assert_eq!(error_code(&disabled), DISPATCH_ERROR);
    assert!(
        disabled["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("disabled"))
    );
    assert_eq!(
        error_code(&rpc(&mut s, "input", json!({"action": "click"}))),
        INVALID_PARAMS
    );
    assert_eq!(
        error_code(&rpc(&mut s, "screenshot", json!({"bogus": 1}))),
        INVALID_PARAMS
    );
    let text = rpc(
        &mut s,
        "input",
        json!({"action": "type_text", "target": {"key": "agree"}, "text": "x"}),
    );
    assert_eq!(text["error"]["data"]["kind"], json!("not_a_text_field"));
    assert_eq!(s.harness().app().saved, 0, "failed requests changed nothing");
}

#[test]
fn malformed_messages_get_standard_errors_and_notifications_get_no_answer() {
    let mut s = server();
    let parse: Value = serde_json::from_str(&s.handle_line("{not json").expect("answered")).expect("JSON");
    assert_eq!((error_code(&parse), parse["id"].clone()), (PARSE_ERROR, Value::Null));
    for bad in ["[]", "3", "{\"id\": 1}", "{\"id\": 2, \"method\": 7}"] {
        let answer: Value = serde_json::from_str(&s.handle_line(bad).expect("answered")).expect("JSON");
        assert_eq!(error_code(&answer), INVALID_REQUEST, "{bad}");
    }
    let note = json!({"jsonrpc": "2.0", "method": "input", "params": {"action": "click", "target": {"key": "save"}}})
        .to_string();
    assert_eq!(s.handle_line(&note), None);
    assert_eq!(s.harness().app().saved, 1, "a notification still runs");
}

#[test]
fn a_batch_is_answered_in_one_array_without_answers_for_notifications() {
    let mut s = server();
    let batch = json!([
        {"jsonrpc": "2.0", "id": 1, "method": "hello"},
        {"jsonrpc": "2.0", "method": "input", "params": {"action": "click", "target": {"key": "save"}}},
        {"jsonrpc": "2.0", "id": "b", "method": "stats"}
    ])
    .to_string();
    let answers: Vec<Value> = serde_json::from_str(&s.handle_line(&batch).expect("answered")).expect("an array");
    assert_eq!(answers.len(), 2);
    assert_eq!(
        (answers[0]["id"].clone(), answers[1]["id"].clone()),
        (json!(1), json!("b"))
    );
    assert_eq!(answers[1]["result"]["format"], json!(1));
    assert_eq!(s.harness().app().saved, 1);
}

#[test]
fn lines_in_lines_out_skipping_blanks() {
    let mut s = server();
    let requests = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"hello\"}\n\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"diagnostics\"}\n{\"jsonrpc\":\"2.0\",\"method\":\"hello\"}\n";
    let mut out = Vec::new();
    serve_lines(&mut s, requests.as_bytes(), &mut out).expect("served");
    let lines: Vec<Value> = String::from_utf8(out)
        .expect("text")
        .lines()
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect();
    assert_eq!(lines.len(), 2, "the notification gets no line");
    assert_eq!(lines[1]["result"], json!([]));
}

#[cfg(unix)]
fn socket_path() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("zelazo-{}-{nanos}.sock", std::process::id()))
}

/// Serves one connection at `endpoint` on a thread, asks two requests over it and returns what the application saved.
fn talk_over(endpoint: &Endpoint) -> u32 {
    let served = endpoint.clone();
    let handle = std::thread::spawn(move || {
        let mut s = server();
        serve_socket(&mut s, &served, Some(1)).expect("served");
        s.harness().app().saved
    });
    let stream = (0..200)
        .find_map(|_| {
            endpoint.connect().ok().or_else(|| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            })
        })
        .expect("the endpoint appears");
    let mut reader = BufReader::new(stream.try_clone().expect("clone"));
    let mut writer = stream;
    let mut ask = |request: Value| {
        writeln!(writer, "{request}").expect("write");
        let mut line = String::new();
        reader.read_line(&mut line).expect("read");
        serde_json::from_str::<Value>(&line).expect("JSON")
    };
    assert_eq!(
        ask(json!({"jsonrpc": "2.0", "id": 1, "method": "hello"})).pointer("/result/protocol_format"),
        Some(&json!(1))
    );
    assert_eq!(
        ask(
            json!({"jsonrpc": "2.0", "id": 2, "method": "input", "params": {"action": "click", "target": {"key": "save"}}})
        )
        .pointer("/result/messages"),
        Some(&json!(["Save"]))
    );
    drop(writer);
    drop(reader);
    handle.join().expect("server thread")
}

#[cfg(unix)]
#[test]
fn a_controller_can_talk_to_the_server_over_a_unix_socket() {
    let path = socket_path();
    assert_eq!(talk_over(&Endpoint::Unix(path.clone())), 1);
    assert!(!path.exists(), "the socket file is removed when serving ends");
}

#[test]
fn a_controller_can_talk_to_the_server_over_a_loopback_port() {
    // A free port, given back before the server takes it: the test runs where port 0 could not be told to the client.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|probe| probe.local_addr())
        .expect("a free port")
        .port();
    let endpoint = Endpoint::parse(format!("127.0.0.1:{port}").as_ref()).expect("a loopback address");
    assert_eq!(talk_over(&endpoint), 1);
}

fn mcp(server: &mut McpServer<Form>, request: &Value) -> Option<Value> {
    server
        .handle_line(&request.to_string())
        .map(|line| serde_json::from_str(&line).expect("JSON"))
}

#[test]
fn mcp_initializes_lists_tools_and_calls_them_with_text_and_image_content() {
    let mut m = McpServer::new(server());
    let init = mcp(
        &mut m,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
    )
    .expect("answered");
    assert_eq!(init["result"]["serverInfo"]["name"], json!("zelazo"));
    assert!(init["result"]["capabilities"]["tools"].is_object());
    assert!(
        mcp(
            &mut m,
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .is_none()
    );
    let list = mcp(&mut m, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).expect("answered");
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"zelazo_tree") && names.contains(&"zelazo_input") && names.contains(&"zelazo_screenshot"));

    let call = |m: &mut McpServer<Form>, name: &str, arguments: Value| {
        mcp(m, &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": name, "arguments": arguments}})).expect("answered")
    };
    let clicked = call(
        &mut m,
        "zelazo_input",
        json!({"action": "click", "target": {"key": "save"}}),
    );
    assert_eq!(clicked["result"]["isError"], json!(false));
    let text = clicked["result"]["content"][0]["text"].as_str().expect("text");
    assert_eq!(
        serde_json::from_str::<Value>(text).expect("JSON")["messages"],
        json!(["Save"])
    );
    let tree = call(&mut m, "zelazo_tree", Value::Null);
    let dump: TreeDump =
        serde_json::from_str(tree["result"]["content"][0]["text"].as_str().expect("text")).expect("a TreeDump");
    assert!(dump.nodes.len() > 5);
    let shot = call(&mut m, "zelazo_screenshot", Value::Null);
    assert_eq!(shot["result"]["content"][0]["type"], json!("image"));
    assert_eq!(shot["result"]["content"][0]["mimeType"], json!("image/png"));
    assert_eq!(shot["result"]["content"][1]["text"], json!("320x240"));

    let failed = call(
        &mut m,
        "zelazo_input",
        json!({"action": "click", "target": {"key": "nope"}}),
    );
    assert_eq!(failed["result"]["isError"], json!(true));
    assert!(
        failed["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|t| t.contains("no node")),
        "{failed}"
    );
    assert_eq!(error_code(&call(&mut m, "zelazo_teleport", json!({}))), INVALID_PARAMS);
    assert_eq!(
        error_code(&mcp(&mut m, &json!({"jsonrpc": "2.0", "id": 4, "method": "resources/list"})).expect("answered")),
        METHOD_NOT_FOUND
    );
}

#[test]
fn the_ui_state_moves_from_one_server_to_another() {
    let mut old = server();
    result(&mut old, "input", json!({"action": "focus", "target": {"key": "name"}}));
    result(
        &mut old,
        "input",
        json!({"action": "type_text", "target": {"key": "name"}, "text": "Ola"}),
    );
    let state = result(&mut old, "ui", json!({}));
    assert_eq!(state["focus"], "name");
    assert_eq!(state["format"], 1);

    let mut new = server();
    let restored = result(&mut new, "ui", json!({"set": state}));
    assert_eq!(restored["focus"], "name");
    let tree = result(&mut new, "tree", json!({}));
    let focused: Vec<&str> = tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|node| node["focused"] == true)
        .filter_map(|node| node["key"].as_str())
        .collect();
    assert_eq!(focused, ["name"]);
    assert_eq!(
        error_code(&rpc(&mut new, "ui", json!({"set": {"nonsense": 1}}))),
        -32602
    );
}

#[cfg(unix)]
#[test]
fn a_connection_that_sends_no_text_ends_alone() {
    let endpoint = Endpoint::Unix(socket_path());
    let served = endpoint.clone();
    let handle = std::thread::spawn(move || serve_socket(&mut server(), &served, Some(2)));
    let connect = || {
        (0..200)
            .find_map(|_| {
                endpoint.connect().ok().or_else(|| {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    None
                })
            })
            .expect("the endpoint answers")
    };
    let mut broken = connect();
    broken.write_all(b"\xff\xfe\n").expect("write");
    drop(broken);
    let mut writer = connect();
    let mut reader = BufReader::new(writer.try_clone().expect("clone"));
    writeln!(writer, r#"{{"jsonrpc":"2.0","id":1,"method":"hello"}}"#).expect("write");
    let mut line = String::new();
    reader.read_line(&mut line).expect("read");
    assert!(line.contains("protocol_format"), "{line}");
    drop((reader, writer));
    handle.join().expect("the server").expect("served");
}
