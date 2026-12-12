//! Input method composition driven through the protocol, the way an agent tests it without an input method.

use serde_json::json;
use zelazo_protocol::NO_SUCH_NODE;

use crate::common::{error_code, result, rpc, server};

fn shown(tree: &serde_json::Value, key: &str) -> Option<String> {
    tree["nodes"]
        .as_array()?
        .iter()
        .find(|node| node["key"] == json!(key))?["text"]
        .as_str()
        .map(str::to_owned)
}

#[test]
fn composed_text_is_shown_at_the_caret_and_reaches_the_application_only_when_committed() {
    let mut s = server();
    result(
        &mut s,
        "input",
        json!({"action": "type_text", "target": {"key": "name"}, "text": "ab"}),
    );
    result(&mut s, "input", json!({"action": "key", "key": "left"}));
    result(
        &mut s,
        "input",
        json!({"action": "ime_preedit", "text": "にほ", "cursor": 3, "cursor_end": 6}),
    );
    let tree = result(&mut s, "tree", json!(null));
    assert_eq!(shown(&tree, "name-text").as_deref(), Some("aにほb"));
    for mark in ["name-composition", "name-composition-active"] {
        assert!(
            tree["nodes"]
                .as_array()
                .is_some_and(|nodes| nodes.iter().any(|node| node["key"] == json!(mark))),
            "{mark}"
        );
    }
    assert_eq!(s.harness().app().name, "ab", "not typed yet");

    result(&mut s, "input", json!({"action": "ime_commit", "text": "日本"}));
    assert_eq!(s.harness().app().name, "a日本b");
    let tree = result(&mut s, "tree", json!(null));
    assert_eq!(shown(&tree, "name-text").as_deref(), Some("a日本b"));
    assert!(
        tree["nodes"]
            .as_array()
            .is_some_and(|nodes| nodes.iter().all(|node| node["key"] != json!("name-composition")))
    );

    result(&mut s, "input", json!({"action": "ime_preedit", "text": "x"}));
    result(&mut s, "input", json!({"action": "ime_preedit", "text": ""}));
    let tree = result(&mut s, "tree", json!(null));
    assert_eq!(shown(&tree, "name-text").as_deref(), Some("a日本b"), "cancelled");
}

#[test]
fn composing_needs_a_focused_text_field() {
    let mut s = server();
    let refused = rpc(&mut s, "input", json!({"action": "ime_preedit", "text": "x"}));
    assert_eq!(error_code(&refused), NO_SUCH_NODE);
    result(&mut s, "input", json!({"action": "focus", "target": {"key": "save"}}));
    let refused = rpc(&mut s, "input", json!({"action": "ime_commit", "text": "x"}));
    assert_eq!(error_code(&refused), NO_SUCH_NODE);
    result(&mut s, "input", json!({"action": "ime_commit", "text": ""}));
    assert_eq!(s.harness().app().name, "");
}
