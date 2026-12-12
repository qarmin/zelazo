//! `explore` over the protocol: the report, the application's check, and the care an application on live data asks for.

use serde_json::json;
use zelazo_protocol::{INVALID_PARAMS, Server};
use zelazo_test::Harness;

use crate::common::{Form, error_code, result, rpc, server};

#[test]
fn explore_acts_on_the_form_and_reports_coverage() {
    let mut server = server();
    let done = result(
        &mut server,
        "explore",
        json!({"seed": 1, "steps": 80, "blind_percent": 0}),
    );
    assert_eq!(
        (done["passed"].as_bool(), done["steps"].as_u64()),
        (Some(true), Some(80)),
        "{done}"
    );
    assert!(done["hit"].as_u64() > Some(0), "{done}");
    assert!(server.harness().app().saved > 0);
}

#[test]
fn the_application_check_registered_on_the_server_runs_after_every_step() {
    let mut server = Server::new(Harness::new(Form::default()).size(320, 240)).with_explore_check(|form: &Form| {
        if form.saved > 0 {
            vec!["saved".to_owned()]
        } else {
            Vec::new()
        }
    });
    let done = result(
        &mut server,
        "explore",
        json!({"seed": 2, "steps": 200, "blind_percent": 0}),
    );
    assert_eq!(done["passed"], json!(false));
    assert_eq!(done["errors"][0]["rule"], json!("app"));
    assert!(!done["last_steps"].as_array().unwrap().is_empty());
}

#[test]
fn an_application_on_live_data_explores_only_with_live() {
    let mut server = Server::new(Harness::new(Form::default()).size(320, 240)).with_live_data();
    let refused = rpc(&mut server, "explore", json!({"seed": 1, "steps": 5}));
    assert_eq!(error_code(&refused), INVALID_PARAMS);
    assert_eq!(refused["error"]["data"]["kind"], json!("live_data"));
    let done = result(&mut server, "explore", json!({"seed": 1, "steps": 5, "live": true}));
    assert_eq!(done["steps"], json!(5));
}

#[test]
fn explore_writes_its_report_where_asked() {
    let mut server = server();
    let dir = std::env::temp_dir().join(format!("zelazo-protocol-explore-{}", std::process::id()));
    let done = result(
        &mut server,
        "explore",
        json!({"seed": 3, "steps": 10, "report": dir.to_string_lossy(), "themes": ["neon"]}),
    );
    assert_eq!(done["report"], json!(dir.to_string_lossy()));
    assert!(dir.join("report.md").exists() && dir.join("steps.jsonl").exists());
    std::fs::remove_dir_all(dir).unwrap();
    let bad = rpc(&mut server, "explore", json!({"seed": 1, "themes": ["pink"]}));
    assert_eq!(error_code(&bad), INVALID_PARAMS);
}
