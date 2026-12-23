use super::*;

#[test]
fn a_node_stays_small_since_big_trees_are_bound_by_memory_traffic() {
    assert!(size_of::<Node>() <= 512, "{}", size_of::<Node>());
}

fn sample() -> Node {
    Node::container("root").with_children([
        Node::container("form").with_children([
            Node::new("save", Role::Button).child(Node::text("save_label", "Save")),
            Node::new("cancel", Role::Button).named("Cancel"),
        ]),
        Node::text("footer", "v1"),
    ])
}

#[test]
fn visit_is_pre_order_with_paths_and_indices() {
    let mut seen = Vec::new();
    sample().visit(|node, path| seen.push((node.key.to_string(), path.to_string(), path.idx().to_vec())));
    let keys: Vec<&str> = seen.iter().map(|(key, _, _)| key.as_str()).collect();
    assert_eq!(keys, ["root", "form", "save", "save_label", "cancel", "footer"]);
    assert_eq!(seen[3].1, "root/form/save/save_label");
    assert_eq!(seen[3].2, [0, 0, 0]);
    assert_eq!(seen[5].2, [1]);
}

#[test]
fn visit_indexed_gives_the_indices_of_visit_and_path_at_its_paths() {
    let tree = sample();
    let mut paths = Vec::new();
    tree.visit(|node, path| paths.push((node.key.clone(), path.clone())));
    let mut indexed = Vec::new();
    tree.visit_indexed(|node, idx| indexed.push((node.key.clone(), tree.path_at(idx).unwrap())));
    assert_eq!(indexed, paths);
    assert!(tree.path_at(&[0, 9]).is_none());
}

#[test]
fn find_and_at_idx_agree() {
    let tree = sample();
    let by_key = tree.find(&NodeKey::new("cancel")).unwrap();
    assert_eq!(tree.at_idx(&[0, 1]).unwrap(), by_key);
    assert!(tree.find(&NodeKey::new("missing")).is_none());
    assert!(tree.at_idx(&[0, 9]).is_none());
    assert_eq!(tree.at_idx(&[]).unwrap().key.as_str(), "root");
    assert_eq!(tree.count(), 6);
}

#[test]
fn deep_trees_do_not_overflow_the_stack() {
    let mut node = Node::container("leaf");
    for depth in 0..50_000 {
        node = Node::container(format!("n{depth}")).child(node);
    }
    assert_eq!(node.count(), 50_001);
    // Dropping a tree this deep is recursive and would overflow the stack; validation caps real trees at MAX_DEPTH.
    std::mem::forget(node);
}

#[test]
fn default_fields_are_not_serialized() {
    let json = serde_json::to_string(&Node::container("a")).unwrap();
    assert_eq!(json, "{\"key\":\"a\"}");
    let button = Node::new("ok", Role::Button).listening(EventKind::Press).named("OK");
    let json = serde_json::to_string(&button).unwrap();
    assert_eq!(
        json,
        "{\"key\":\"ok\",\"role\":\"button\",\"name\":{\"literal\":\"OK\"},\"listens\":[\"press\"]}"
    );
    assert_eq!(serde_json::from_str::<Node>(&json).unwrap(), button);
}

#[test]
fn unknown_node_fields_are_rejected() {
    serde_json::from_str::<Node>("{\"key\":\"a\",\"colour\":\"red\"}").unwrap_err();
}
