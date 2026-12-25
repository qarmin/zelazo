use zelazo_app::{Key, Modifiers};
use zelazo_example_canvas_graph::{Editor, graph::Graph, run};
use zelazo_ir::Primitive;
use zelazo_test::{Harness, Selector};
use zelazo_theme::TextScale;

fn harness() -> Harness<Editor> {
    Harness::new(Editor::new(Graph::sample())).size(780, 600)
}

fn edge_start(h: &Harness<Editor>, key: &str) -> Option<[f32; 2]> {
    match &h.runtime().node().find(&key.into())?.kind {
        Primitive::Polyline(line) => line.points.first().copied(),
        _ => None,
    }
}

#[test]
fn dragging_a_card_moves_it_and_its_edges_follow() {
    let mut h = harness();
    h.assert_clean();
    let card = h.rect("node-0").unwrap();
    let before = edge_start(&h, "edge-0-1").unwrap();
    let (x, y) = (card.x + 20.0, card.y + 10.0);
    h.drag(Selector::Point(x, y), Selector::Point(x + 40.0, y + 25.0))
        .unwrap();
    let moved = h.rect("node-0").unwrap();
    assert_eq!((moved.x - card.x, moved.y - card.y), (40.0, 25.0));
    assert_eq!(
        edge_start(&h, "edge-0-1").unwrap(),
        [before[0] + 40.0, before[1] + 25.0]
    );
    assert_eq!(h.cursor_at(moved.x + 20.0, moved.y + 10.0), zelazo_ir::Cursor::Move);
    h.assert_clean();
}

#[test]
fn a_small_window_scrolls_to_every_card() {
    let mut h = Harness::new(Editor::new(Graph::sample())).size(300, 320);
    h.assert_clean();
    let last = h.app().graph.nodes.last().unwrap().id;
    h.scroll("board", 2_000.0, 2_000.0).unwrap();
    let (card, board) = (
        h.rect(format!("node-{last}").as_str()).unwrap(),
        h.rect("board").unwrap(),
    );
    assert!(
        card.x + card.width > board.x && card.x < board.x + board.width,
        "{card:?} is out of {board:?}"
    );
    h.click("canvas").unwrap();
    h.assert_clean();
}

#[test]
fn a_port_then_a_node_makes_an_edge_and_delete_removes_a_node_with_its_edges() {
    let mut h = harness();
    let port = h.rect("node-3-out").unwrap();
    h.click(Selector::Point(port.x + 6.0, port.y + 6.0)).unwrap();
    assert!(h.app().status().starts_with("Press the node Camera wall should feed"));
    let alert = h.rect("node-4").unwrap();
    h.click(Selector::Point(alert.x + 30.0, alert.y + 30.0)).unwrap();
    assert!(h.app().graph.edges.contains(&(3, 4)));
    assert!(h.runtime().node().find(&"edge-3-4".into()).is_some());

    h.press_key(Key::Delete, Modifiers::NONE).unwrap();
    assert!(h.app().graph.node(4).is_none());
    assert!(h.app().graph.edges.iter().all(|&(a, b)| a != 4 && b != 4));
    h.click("add").unwrap();
    assert_eq!(h.app().graph.nodes.len(), 5);
    h.assert_clean();
}

#[test]
fn the_command_line_writes_a_picture() {
    let dir = std::env::temp_dir().join(format!("zelazo-graph-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("graph.png");
    assert!(
        run(["--png", path.to_str().unwrap()].map(String::from))
            .unwrap()
            .starts_with("wrote")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_right_click_on_a_card_deletes_it_and_on_the_canvas_adds_a_card_there() {
    let mut h = harness();
    let alert = h.rect("node-4").unwrap();
    h.context_click(Selector::Point(alert.x + 20.0, alert.y + 20.0))
        .unwrap();
    assert_eq!(h.app().menu.map(|menu| menu.node), Some(Some(4)));
    assert_eq!(h.text("menu-item-1-label").as_deref(), Some("Delete"));
    let delete = h.rect("menu-item-1").unwrap();
    h.click(Selector::Point(delete.x + 10.0, delete.y + 5.0)).unwrap();
    assert!(h.app().graph.node(4).is_none() && h.app().menu.is_none());

    let canvas = h.rect("canvas").unwrap();
    h.context_click(Selector::Point(canvas.x + 400.0, canvas.y + 330.0))
        .unwrap();
    let add = h.rect("menu-item-0").unwrap();
    h.click(Selector::Point(add.x + 10.0, add.y + 5.0)).unwrap();
    let added = h.app().graph.nodes.last().unwrap();
    assert_eq!((added.x, added.y), (400.0, 330.0), "where the canvas was right-clicked");
    h.assert_clean();
}

#[test]
fn a_recorded_session_replays_into_a_fresh_graph() {
    use zelazo_protocol::Server;

    let mut server = Server::new(harness()).with_replay(|| Editor::new(Graph::sample()));
    let ask = |server: &mut Server<Editor>, line: String| -> serde_json::Value {
        serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON")
    };
    let card = server.harness_mut().rect("node-0").unwrap();
    let (x, y) = (card.x + 20.0, card.y + 10.0);
    let drag = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "input", "params": {"action": "drag",
        "from": {"point": {"x": x, "y": y}}, "to": {"point": {"x": x + 30.0, "y": y}}}});
    ask(&mut server, drag.to_string());
    ask(
        &mut server,
        r#"{"jsonrpc":"2.0","id":2,"method":"input","params":{"action":"click","target":{"key":"add"}}}"#.to_owned(),
    );
    let log = ask(&mut server, r#"{"jsonrpc":"2.0","id":3,"method":"record"}"#.to_owned())["result"].clone();

    let mut fresh = Server::new(harness()).with_replay(|| Editor::new(Graph::sample()));
    let replay = serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "replay", "params": {"log": log}});
    ask(&mut fresh, replay.to_string());
    let graph = &fresh.harness().app().graph;
    assert_eq!(graph.nodes.len(), 6, "the added card");
    assert_eq!(graph.nodes[0].x, 60.0, "and the move");
}

#[test]
fn a_deleted_card_leaves_the_tree_at_once_and_fades_out_on_screen() {
    let mut h = harness();
    let drawn = |h: &mut Harness<Editor>, key: &str| {
        let (list, _) = h.display_list().expect("a display list");
        list.commands.iter().any(|command| command.key.as_str() == key)
    };
    assert!(drawn(&mut h, "node-4"));
    h.click("node-4").unwrap();
    h.press_key(Key::Delete, Modifiers::NONE).unwrap();
    assert!(
        h.rect("node-4").is_err(),
        "gone from the tree, the protocol and hit tests"
    );
    assert!(drawn(&mut h, "node-4"), "still fading on screen");
    h.clock().advance(300);
    assert!(!drawn(&mut h, "node-4"), "gone once the fade ended");
    assert_eq!(h.next_animation_ms(), None);
    h.assert_clean();
}

#[test]
fn a_whole_drag_is_one_step_back_and_a_deleted_card_returns_with_its_edges() {
    let mut h = harness();
    let sample = Graph::sample();
    let card = h.rect("node-0").unwrap();
    let (x, y) = (card.x + 20.0, card.y + 10.0);
    h.press_down((x, y)).unwrap();
    for step in 1..=5 {
        h.drag_to(x + 8.0 * step as f32, y).unwrap();
    }
    h.release((x + 40.0, y)).unwrap();
    let moved = h.app().graph.clone();
    h.key(Key::Delete).unwrap();
    assert_eq!(h.app().graph.nodes.len(), sample.nodes.len() - 1);

    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().graph, moved);
    h.click("undo").unwrap();
    assert_eq!(h.app().graph, sample);
    assert!(!h.app().history.can_undo(), "selecting the card was no change");
    h.press_key(Key::Char('y'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().graph, moved);
    h.click("add").unwrap();
    assert!(!h.app().history.can_redo());
    h.assert_clean();
}

#[test]
fn cards_are_moved_connected_and_deleted_without_a_pointer() {
    let mut h = harness();
    let sample = Graph::sample();
    h.focus("node-3-out").unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().linking, Some(3));
    h.focus("node-4").unwrap();
    h.key(Key::Space).unwrap();
    assert!(h.app().graph.edges.contains(&(3, 4)));

    let before = h.rect("node-4").unwrap();
    h.key(Key::Left).unwrap();
    h.press_key(Key::Up, Modifiers::SHIFT).unwrap();
    let after = h.rect("node-4").unwrap();
    assert_eq!((after.x - before.x, after.y - before.y), (-10.0, -50.0));
    h.click("undo").unwrap();
    assert_eq!(h.rect("node-4").unwrap(), before, "moves of one card are one step");

    h.click("node-4").unwrap();
    h.focus("node-0").unwrap();
    h.key(Key::Delete).unwrap();
    assert!(
        h.app().graph.node(0).is_none(),
        "the focused card, not the selected one"
    );
    assert_eq!(h.app().graph.nodes.len(), sample.nodes.len() - 1);
    h.assert_clean();
}

#[test]
fn a_title_in_a_larger_system_text_stays_in_its_card() {
    let mut h = harness();
    h.set_text_scale(TextScale::new(2.0).expect("a scale"));
    h.assert_clean();
}
