//! The server as the tools of an MCP client.

use serde_json::{Value, json};
use zelazo_protocol::{INVALID_PARAMS, METHOD_NOT_FOUND, McpServer};
use zelazo_test::TreeDump;

use crate::common::{Form, error_code, server};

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
