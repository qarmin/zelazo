//! Pointing at a node for a control client (`window` with `pick`).

use serde_json::Value;
use zelazo_app::Key;
use zelazo_scene::Op;
use zelazo_shell::{Cursor, Session};

use crate::app::{Page, center, click, session};

fn window(session: &mut Session<Page>, params: &str) -> Value {
    let request = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"window","params":{params}}}"#);
    let answer = session.request(&request).expect("an answer");
    let mut answer: Value = serde_json::from_str(&answer).expect("JSON");
    answer.get_mut("result").expect("a result").take()
}

fn outlined(session: &mut Session<Page>) -> Option<String> {
    let overlay = session.paint().expect("a frame").overlay?;
    overlay.commands.iter().find_map(|command| match &command.op {
        Op::Text { text, .. } => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn a_press_names_the_node_instead_of_reaching_the_application() {
    let mut session = session();
    assert_eq!(window(&mut session, r#"{"pick":true}"#)["picking"], true);
    assert_eq!(outlined(&mut session), None, "the pointer is not in the window");
    let (x, y) = center(&mut session, "count");
    session.pointer_moved(x, y);
    assert_eq!(session.cursor(), Cursor::Crosshair);
    let label = outlined(&mut session).unwrap();
    assert!(label.starts_with("count"), "{label}");

    click(&mut session, "count", 0);
    assert_eq!(session.harness().app().count, 0, "the application heard nothing");
    let answer = window(&mut session, "{}");
    assert_eq!(answer["picking"], false);
    assert_eq!(answer["picked"]["control"], "count");
    assert_eq!(answer["picked"]["window"], 0);
    let path = answer["picked"]["node"]["path"].as_str().unwrap();
    assert!(path.starts_with("root/count"), "{path}");
    assert_eq!(outlined(&mut session), None);

    click(&mut session, "count", 5_000);
    assert_eq!(session.harness().app().count, 1, "the next press is the application's");
}

#[test]
fn escape_and_a_request_stop_waiting() {
    let mut session = session();
    window(&mut session, r#"{"pick":true}"#);
    session.key(Key::Escape);
    let answer = window(&mut session, "{}");
    assert_eq!(answer["picking"], false);
    assert!(answer.get("picked").is_none());
    window(&mut session, r#"{"pick":true}"#);
    assert_eq!(window(&mut session, r#"{"pick":false}"#)["picking"], false);
}

#[test]
fn a_new_request_forgets_the_last_node_and_a_disabled_control_can_be_picked() {
    let mut session = session();
    window(&mut session, r#"{"pick":true}"#);
    click(&mut session, "locked", 0);
    assert_eq!(window(&mut session, "{}")["picked"]["control"], "locked");
    assert!(window(&mut session, r#"{"pick":true}"#).get("picked").is_none());
}

#[test]
fn a_finger_points_too() {
    let mut session = session();
    let (x, y) = center(&mut session, "count");
    window(&mut session, r#"{"pick":true}"#);
    session.touch(1, zelazo_shell::Finger::Down, (x, y), 0);
    session.touch(1, zelazo_shell::Finger::Up, (x, y), 30);
    assert_eq!(session.harness().app().count, 0);
    assert_eq!(window(&mut session, "{}")["picked"]["control"], "count");
}
