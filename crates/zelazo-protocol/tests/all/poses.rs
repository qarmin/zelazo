//! `poses` on a running form and the `pose` input that holds one node in a state.

use serde_json::{Value, json};

use crate::common::{error_code, result, rpc, server};

#[test]
fn poses_puts_every_control_through_its_states_and_leaves_the_form_as_it_was() {
    let mut server = server();
    let before = result(&mut server, "ui", json!({}));
    let swept = result(&mut server, "poses", json!({}));
    assert_eq!(swept["problems"], json!([]), "{swept}");
    let looked: Vec<String> = swept["looks"]
        .as_array()
        .expect("looks")
        .iter()
        .map(|look| {
            format!(
                "{} {}",
                look["key"].as_str().unwrap_or(""),
                look["pose"].as_str().unwrap_or("")
            )
        })
        .collect();
    for expected in ["name pressed", "save hovered", "save focused", "locked pressed"] {
        assert!(looked.iter().any(|look| look == expected), "{expected}: {looked:?}");
    }
    assert!(
        !looked.iter().any(|look| look == "locked focused"),
        "a disabled button takes no focus"
    );
    assert_eq!(result(&mut server, "ui", json!({})), before);
    assert_eq!(server.harness().app().saved, 0);

    let brief = result(
        &mut server,
        "poses",
        json!({"within": {"key": "save"}, "poses": ["hovered"], "brief": true}),
    );
    assert_eq!((brief["visited"].as_u64(), &brief["looks"]), (Some(1), &json!([])));

    let dir = std::env::temp_dir().join(format!("zelazo-protocol-poses-{}", std::process::id()));
    let path = dir.join("form");
    result(&mut server, "poses", json!({"path": path.to_str(), "brief": true}));
    assert!(dir.join("form.png").exists() && dir.join("form.json").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_pose_input_holds_the_state_until_the_pointer_leaves() {
    let mut server = server();
    result(
        &mut server,
        "input",
        json!({"action": "pose", "target": {"key": "save"}, "pose": "pressed"}),
    );
    let tree = result(&mut server, "tree", json!({"within": {"key": "save"}}));
    let save = tree["nodes"]
        .as_array()
        .and_then(|nodes| nodes.iter().find(|node| node["key"] == "save"))
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(save["pressed"], json!(true), "{save}");
    result(&mut server, "input", json!({"action": "pointer_leave"}));
    assert_eq!(server.harness().app().saved, 0, "a held press that leaves is no click");
    let clicked = json!({"action": "pose", "target": {"key": "save"}, "pose": "clicked"});
    assert_eq!(
        error_code(&rpc(&mut server, "input", clicked)),
        -32602,
        "only the three poses"
    );
}
