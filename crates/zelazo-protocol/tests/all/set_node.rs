//! `set` with `node`: an agent tries a change on the running view without touching the application's code.

use serde_json::{Value, json};
use zelazo_protocol::{DISPATCH_ERROR, INVALID_PARAMS, NO_SUCH_NODE, Server};

use crate::common::{Form, error_code, result, rpc, server};

fn y_of(s: &mut Server<Form>, key: &str) -> f64 {
    let tree = result(s, "tree", Value::Null);
    tree.get("nodes")
        .and_then(Value::as_array)
        .and_then(|nodes| nodes.iter().find(|node| node.get("key") == Some(&json!(key))))
        .and_then(|node| node.pointer("/rect/y"))
        .and_then(Value::as_f64)
        .expect("a laid out node")
}

#[test]
fn a_patch_changes_the_node_stays_over_rebuilds_and_can_be_taken_back() {
    let mut s = server();
    let before = y_of(&mut s, "agree");
    let set = result(
        &mut s,
        "set",
        json!({"node": {"target": {"key": "root"}, "patch": {"layout": {"gap": 24.0}}}}),
    );
    assert_eq!(set["ok"], json!(true));
    assert_eq!(set["node"]["layout"]["gap"], json!(24.0));
    assert_eq!(set["node"]["key"], json!("root"));
    assert!(set["node"].get("children").is_none(), "the node alone");
    let moved = y_of(&mut s, "agree");
    assert!(moved > before + 5.0, "{before} -> {moved}");

    result(&mut s, "input", json!({"action": "click", "target": {"key": "save"}}));
    assert_eq!(s.harness().app().saved, 1);
    assert_eq!(
        y_of(&mut s, "agree").to_bits(),
        moved.to_bits(),
        "the view was built again, the change stays"
    );
    let diagnostics = result(&mut s, "diagnostics", Value::Null);
    assert!(!diagnostics.to_string().contains("W-APP-004"), "{diagnostics}");

    let reset = result(
        &mut s,
        "set",
        json!({"node": {"target": {"key": "root"}, "reset": true}}),
    );
    assert_ne!(reset["node"]["layout"]["gap"], json!(24.0));
    assert_eq!(y_of(&mut s, "agree").to_bits(), before.to_bits());
}

#[test]
fn patches_add_up_and_reset_nodes_takes_all_of_them_back() {
    let mut s = server();
    let label = |s: &mut Server<Form>| {
        let tree = result(s, "tree", Value::Null);
        tree["nodes"]
            .as_array()
            .and_then(|nodes| nodes.iter().find(|node| node["key"] == json!("save")))
            .map(|node| {
                (
                    node["name"].clone(),
                    node["state"]["disabled"].clone(),
                    node["cursor"].clone(),
                )
            })
            .expect("the save button")
    };
    let original = label(&mut s);
    result(
        &mut s,
        "set",
        json!({"node": {"target": {"key": "save"}, "patch": {"state": {"disabled": true}}}}),
    );
    result(
        &mut s,
        "set",
        json!({"node": {"target": {"key": "save"}, "patch": {"cursor": "not_allowed", "name": {"literal": "Nie teraz"}}}}),
    );
    assert_eq!(label(&mut s), (json!("Nie teraz"), json!(true), json!("not_allowed")));
    let refused = rpc(&mut s, "input", json!({"action": "click", "target": {"key": "save"}}));
    assert_eq!(error_code(&refused), DISPATCH_ERROR, "a disabled node takes no click");

    result(&mut s, "set", json!({"reset_nodes": true}));
    assert_eq!(label(&mut s), original);
    result(&mut s, "input", json!({"action": "click", "target": {"key": "save"}}));
    assert_eq!(s.harness().app().saved, 1);
}

#[test]
fn a_patch_that_does_not_fit_is_refused_and_changes_nothing() {
    let mut s = server();
    let before = result(&mut s, "tree", Value::Null);
    for (patch, kind) in [
        (json!({"layout": {"no_such_field": 1}}), "invalid_patch"),
        (json!({"children": []}), "invalid_patch"),
        (json!({"key": "other"}), "invalid_patch"),
        (json!({"listens": ["press"]}), "invalid_patch"),
        (json!("gap"), "invalid_patch"),
    ] {
        let refused = rpc(
            &mut s,
            "set",
            json!({"node": {"target": {"key": "root"}, "patch": patch}}),
        );
        assert_eq!(error_code(&refused), INVALID_PARAMS, "{refused}");
        assert_eq!(refused["error"]["data"]["kind"], json!(kind), "{refused}");
    }
    let unknown = rpc(&mut s, "set", json!({"node": {"target": {"key": "nope"}, "patch": {}}}));
    assert_eq!(error_code(&unknown), NO_SUCH_NODE);
    let both = rpc(
        &mut s,
        "set",
        json!({"node": {"target": {"key": "root"}, "patch": {}, "reset": true}}),
    );
    assert_eq!(error_code(&both), INVALID_PARAMS);
    assert_eq!(result(&mut s, "tree", Value::Null), before);
}

#[test]
fn a_value_is_set_outright_and_a_node_that_takes_none_says_so() {
    let mut s = server();
    for text in ["Ola", "Ala", ""] {
        result(
            &mut s,
            "input",
            json!({"action": "set_value", "target": {"key": "name"}, "value": text}),
        );
        assert_eq!(s.harness().app().name, text);
    }
    let refused = rpc(
        &mut s,
        "input",
        json!({"action": "set_value", "target": {"key": "save"}, "value": 3}),
    );
    assert!(refused["error"].is_object(), "{refused}");
}
