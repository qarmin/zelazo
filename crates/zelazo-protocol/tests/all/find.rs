use std::time::Duration;

use serde_json::{Value, json};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_protocol::{AMBIGUOUS, NO_SUCH_NODE, Server, TIMEOUT};
use zelazo_test::{Find, Harness, HarnessError, TreeDump};
use zelazo_widgets::{button, column, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save(u8),
    Load,
    Loaded,
}

#[derive(Default)]
struct Panels {
    saved: Vec<u8>,
    loaded: bool,
}

impl App for Panels {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Save(panel) => self.saved.push(panel),
            Msg::Load => return Task::after(Duration::from_millis(300), Msg::Loaded),
            Msg::Loaded => self.loaded = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let panel = |key: &'static str, save: &'static str, number: u8| {
            column(
                cx,
                key,
                Space::Sm,
                [
                    label(&format!("{key}_title"), format!("Panel {number}")),
                    button(cx, save, "Save").on_press(Msg::Save(number)),
                ],
            )
        };
        let mut rows = vec![
            panel("first", "save_1", 1),
            panel("second", "save_2", 2),
            button(cx, "load", "Load data").on_press(Msg::Load),
        ];
        if self.loaded {
            rows.push(label("status", "Loaded 5 rows"));
        }
        column(cx, "root", Space::Md, rows)
    }
}

fn server() -> Server<Panels> {
    Server::new(Harness::new(Panels::default()).size(320, 320))
}

fn rpc(server: &mut Server<Panels>, method: &str, params: &Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON")
}

fn result(server: &mut Server<Panels>, method: &str, params: &Value) -> Value {
    let answer = rpc(server, method, params);
    assert!(answer.get("error").is_none(), "{method} failed: {answer}");
    answer.get("result").cloned().expect("a result")
}

#[test]
fn a_node_is_found_by_text_role_and_place_and_a_press_on_a_label_presses_its_button() {
    let mut harness = Harness::new(Panels::default()).size(320, 320);
    assert_eq!(harness.resolve(Find::text("Panel 2")).unwrap().as_str(), "second_title");
    assert_eq!(harness.resolve(Find::containing("Load")).unwrap().as_str(), "load");
    assert_eq!(
        harness.resolve(Find::text("Save").within("second")).unwrap().as_str(),
        "save_2"
    );
    assert_eq!(harness.resolve(Find::text("Save").nth(0)).unwrap().as_str(), "save_1");
    let keys = |found: Vec<zelazo_ir::NodeKey>| found.iter().map(|key| key.as_str().to_owned()).collect::<Vec<_>>();
    assert_eq!(
        keys(harness.find_all(&Find::role(zelazo_ir::Role::Button)).unwrap()),
        ["save_1", "save_2", "load"]
    );
    match harness.resolve(Find::text("Save")) {
        Err(HarnessError::Ambiguous { keys, .. }) => assert_eq!(keys.len(), 2),
        other => panic!("two buttons say Save: {other:?}"),
    }
    assert!(matches!(
        harness.resolve(Find::text("Nothing")),
        Err(HarnessError::NoSuchNode(_))
    ));
    assert!(matches!(
        harness.resolve(Find::text("Save").nth(2)),
        Err(HarnessError::NoSuchNode(_))
    ));
    assert_eq!(
        harness.click(Find::text("Save").within("first")).unwrap(),
        Some(Msg::Save(1))
    );
    assert_eq!(harness.app().saved, [1]);
}

#[test]
fn the_protocol_takes_find_selectors_and_names_the_matches_of_an_ambiguous_one() {
    let mut server = server();
    let pressed = result(
        &mut server,
        "input",
        &json!({"action": "click", "target": {"find": {"text": "Save", "within": "second"}}}),
    );
    assert_eq!(pressed["messages"], json!(["Save(2)"]));
    let ambiguous = rpc(
        &mut server,
        "input",
        &json!({"action": "click", "target": {"find": {"text": "Save"}}}),
    );
    assert_eq!(ambiguous["error"]["code"], json!(AMBIGUOUS));
    assert_eq!(ambiguous["error"]["data"]["keys"], json!(["save_1", "save_2"]));
    let missing = rpc(
        &mut server,
        "input",
        &json!({"action": "click", "target": {"find": {"role": "checkbox"}}}),
    );
    assert_eq!(missing["error"]["code"], json!(NO_SUCH_NODE));
    assert_eq!(server.harness().app().saved, [2]);
}

#[test]
fn wait_moves_the_clock_until_the_node_appears_and_times_out_when_it_never_does() {
    let mut server = server();
    let timeout = rpc(
        &mut server,
        "wait",
        &json!({"target": {"key": "status"}, "timeout_ms": 20}),
    );
    assert_eq!(timeout["error"]["code"], json!(TIMEOUT));
    assert_eq!(timeout["error"]["data"]["kind"], json!("timeout"));
    result(
        &mut server,
        "input",
        &json!({"action": "click", "target": {"key": "load"}}),
    );
    let appeared = result(
        &mut server,
        "wait",
        &json!({"target": {"find": {"contains": "Loaded"}}, "advance_ms": 100}),
    );
    assert_eq!(appeared["key"], json!("status"));
    assert_eq!(appeared["applied_messages"], json!(1));
    let gone = result(
        &mut server,
        "wait",
        &json!({"target": {"key": "nothing"}, "gone": true}),
    );
    assert_eq!(gone["key"], Value::Null);
}

#[test]
fn the_tree_is_cut_to_a_subtree_and_to_what_a_user_reads_or_presses() {
    let mut server = server();
    let all: TreeDump = serde_json::from_value(result(&mut server, "tree", &Value::Null)).unwrap();
    let second: TreeDump =
        serde_json::from_value(result(&mut server, "tree", &json!({"within": {"key": "second"}}))).unwrap();
    assert!(second.nodes.len() < all.nodes.len());
    assert_eq!(second.nodes[0].key.as_str(), "second");
    assert_eq!(second.nodes[0].parent, None);
    assert!(second.nodes.iter().all(|node| node.path.starts_with("root/second")));
    assert!(second.nodes.iter().skip(1).all(|node| node.parent.is_some()));
    let pressable: TreeDump =
        serde_json::from_value(result(&mut server, "tree", &json!({"interactive": true}))).unwrap();
    let keys: Vec<&str> = pressable.nodes.iter().map(|node| node.key.as_str()).collect();
    assert_eq!(keys, ["save_1", "save_2", "load"]);
    let read: TreeDump = serde_json::from_value(result(
        &mut server,
        "tree",
        &json!({"text": true, "within": {"key": "first"}}),
    ))
    .unwrap();
    let texts: Vec<&str> = read
        .nodes
        .iter()
        .filter_map(|node| node.text.as_deref().or(node.name.as_deref()))
        .collect();
    assert_eq!(
        texts,
        ["Panel 1", "Save"],
        "the button by its name, its label is not said again"
    );
}

struct Scrolled;

impl App for Scrolled {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
        let row = |index: usize| {
            label(&format!("row_{index}"), format!("Row {index}")).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(30.0),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
        };
        Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(60.0),
                },
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .with_children((0..10).map(row))
    }
}

#[test]
fn on_screen_leaves_out_what_a_scrolling_box_cuts_away_and_visible_only_what_is_hidden() {
    let mut server = Server::new(Harness::new(Scrolled).size(200, 200));
    let mut tree = |params: Value| {
        let line = json!({"jsonrpc": "2.0", "id": 1, "method": "tree", "params": params}).to_string();
        let answer: Value = serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON");
        serde_json::from_value::<TreeDump>(answer.get("result").cloned().expect("a result")).unwrap()
    };
    let seen = tree(json!({"text": true, "on_screen": true}));
    let keys: Vec<&str> = seen.nodes.iter().map(|node| node.key.as_str()).collect();
    assert_eq!(keys, ["row_0", "row_1"]);

    let all = tree(json!({"text": true, "visible": true}));
    assert_eq!(all.nodes.len(), 10, "none of the rows is hidden");
    let cut_away: Vec<&str> = all
        .nodes
        .iter()
        .filter(|node| !node.on_screen)
        .map(|node| node.key.as_str())
        .collect();
    assert_eq!(cut_away.len(), 8, "{cut_away:?}");
}

#[test]
fn diff_says_in_sentences_what_an_input_changed_since_the_last_look() {
    let mut server = server();
    let first = result(&mut server, "diff", &Value::Null);
    assert_eq!(first["baseline"], json!(true));
    assert_eq!(result(&mut server, "diff", &Value::Null)["lines"], json!([]));
    result(
        &mut server,
        "input",
        &json!({"action": "click", "target": {"key": "load"}}),
    );
    result(&mut server, "clock", &json!({"advance_ms": 300}));
    let changed = result(&mut server, "diff", &Value::Null);
    assert_eq!(changed["baseline"], json!(false));
    let lines: Vec<&str> = changed["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        lines.contains(&"label \"Loaded 5 rows\" (status) appeared"),
        "{lines:?}"
    );
    assert_eq!(changed["changes"][0]["kind"], json!("added"));
    result(
        &mut server,
        "input",
        &json!({"action": "click", "target": {"key": "load"}}),
    );
    result(&mut server, "clock", &json!({"advance_ms": 300}));
    let brief = result(&mut server, "diff", &json!({"brief": true}));
    assert_eq!(brief["changes"], json!([]), "only the sentences");
    let tree = result(&mut server, "tree", &Value::Null);
    let same = result(&mut server, "diff", &json!({"before": tree}));
    assert_eq!(same["lines"], json!([]));
    let bad = rpc(&mut server, "diff", &json!({"before": {"nodes": 1}}));
    assert_eq!(bad["error"]["code"], json!(-32602));
}

#[test]
fn a_swipe_scrolls_the_box_under_the_finger() {
    let mut server = Server::new(Harness::new(Scrolled).size(200, 200));
    let swipe = json!({"jsonrpc": "2.0", "id": 1, "method": "input", "params": {
        "action": "swipe", "from": {"point": {"x": 50, "y": 50}}, "to": {"point": {"x": 50, "y": 10}}}})
    .to_string();
    let answer: Value = serde_json::from_str(&server.handle_line(&swipe).expect("an answer")).expect("JSON");
    assert!(answer.get("error").is_none(), "{answer}");
    let offset = server
        .harness()
        .runtime()
        .ui()
        .scroll
        .get(&"list".into())
        .map(|offset| offset.y);
    assert_eq!(offset, Some(40.0));
    assert!(!server.harness().drag_scrolls_now());
}

#[test]
fn a_swipe_with_a_duration_is_a_flick_that_glides_on() {
    let mut server = Server::new(Harness::new(Scrolled).size(200, 200));
    let flick = json!({"jsonrpc": "2.0", "id": 1, "method": "input", "params": {
        "action": "swipe", "from": {"point": {"x": 50, "y": 50}}, "to": {"point": {"x": 50, "y": 10}}, "ms": 32}})
    .to_string();
    let answer: Value = serde_json::from_str(&server.handle_line(&flick).expect("an answer")).expect("JSON");
    assert!(answer.get("error").is_none(), "{answer}");
    let offset = |server: &Server<Scrolled>| {
        server
            .harness()
            .runtime()
            .ui()
            .scroll
            .get(&"list".into())
            .map_or(0.0, |offset| offset.y)
    };
    assert_eq!(offset(&server), 40.0);
    assert!(server.harness().gliding());
    let clock = json!({"jsonrpc": "2.0", "id": 2, "method": "clock", "params": {"advance_ms": 2000}}).to_string();
    server.handle_line(&clock).expect("an answer");
    assert_eq!(offset(&server), 240.0, "it glided to the end of the list");
    assert!(!server.harness().gliding());
}

struct Repeating(u32);

impl App for Repeating {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) -> Task<Msg> {
        self.0 += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        button(cx, "erase", "Erase")
            .on_press(Msg::Load)
            .on_hold(|hold| matches!(hold, zelazo_app::Hold::Repeat(_)).then_some(Msg::Loaded))
    }
}

#[test]
fn a_hold_keeps_the_button_down_while_the_clock_runs() {
    let mut server = Server::new(Harness::new(Repeating(0)).size(200, 100));
    let hold = |ms: u64| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "input", "params": {
            "action": "hold", "target": {"key": "erase"}, "ms": ms}})
        .to_string()
    };
    let answer: Value = serde_json::from_str(&server.handle_line(&hold(700)).expect("an answer")).expect("JSON");
    assert!(answer.get("error").is_none(), "{answer}");
    assert_eq!(
        server.harness().app().0,
        3,
        "repeats at 600, 650 and 700 ms, and no click"
    );
    server.handle_line(&hold(100));
    assert_eq!(server.harness().app().0, 4, "a short one is a click");
}
