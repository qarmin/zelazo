use zelazo_ir::{NodeKey, NodeMark};

use super::*;

#[test]
fn an_item_shows_its_shortcut_muted_at_its_right_end_and_keeps_its_label_as_name() {
    let cx = ViewCx::default();
    let items = [MenuItem::new("Save").shortcut("Ctrl+S"), MenuItem::new("Close")];
    let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let node = |key: &str| built.node.find(&NodeKey::new(key));
    let save = node("m-item-0").unwrap();
    assert_eq!(save.name, Some("Save".into()));
    assert_eq!(save.layout.justify, Justify::SpaceBetween);
    let keys = node("m-item-0-shortcut").unwrap();
    assert_eq!(
        keys.style.foreground.as_ref().map(zelazo_ir::Token::as_str),
        Some(color::ON_SURFACE_MUTED)
    );
    assert!(node("m-item-1-shortcut").is_none());
}

#[test]
fn an_item_with_an_icon_draws_it_before_its_label() {
    let cx = ViewCx::default();
    let items = [MenuItem::new("Firefox").icon("app:firefox"), MenuItem::new("Other")];
    let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let lead = built.node.find(&NodeKey::new("m-item-0-lead")).unwrap();
    let keys: Vec<&str> = lead.children.iter().map(|child| child.key.as_str()).collect();
    assert_eq!(keys, ["m-item-0-icon", "m-item-0-label"]);
    assert_eq!(
        built.node.find(&NodeKey::new("m-item-0")).unwrap().name,
        Some("Firefox".into())
    );
    assert!(built.node.find(&NodeKey::new("m-item-1-icon")).is_none());
    let other = built.node.find(&NodeKey::new("m-item-1-lead")).unwrap();
    let keys: Vec<&str> = other.children.iter().map(|child| child.key.as_str()).collect();
    assert_eq!(keys, ["m-item-1-icon-space", "m-item-1-label"]);
    assert_eq!(other.children[0].layout.size, lead.children[0].layout.size);
}

#[test]
fn a_menu_without_icons_has_no_icon_column() {
    let cx = ViewCx::default();
    let items = [MenuItem::new("Cut"), MenuItem::new("Copy")];
    let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
    assert!(built.node.find(&NodeKey::new("m-item-0-lead")).is_none());
    assert!(built.node.find(&NodeKey::new("m-item-0-icon-space")).is_none());
    assert!(built.node.find(&NodeKey::new("m-item-0-label")).is_some());
}

#[test]
fn a_destructive_item_marks_its_node() {
    let cx = ViewCx::default();
    let items = [MenuItem::new("Rename"), MenuItem::new("Delete").destructive()];
    let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
    let node = |key: &str| built.node.find(&NodeKey::new(key)).unwrap();
    assert!(!node("m-item-0").marks.contains(NodeMark::Destructive));
    assert!(node("m-item-1").marks.contains(NodeMark::Destructive));
}

#[test]
fn a_checked_item_has_a_mark_and_the_labels_of_the_others_stand_under_its_label() {
    let cx = ViewCx::default();
    let items = [
        MenuItem::new("Size").checked(true),
        MenuItem::new("Date").checked(false),
        MenuItem::new("Reset").icon("reset"),
    ];
    let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let lead = |index: usize| -> Vec<String> {
        let lead = built.node.find(&NodeKey::new(format!("m-item-{index}-lead"))).unwrap();
        lead.children
            .iter()
            .map(|part| part.key.as_str().replace(&format!("m-item-{index}"), ""))
            .collect()
    };
    assert_eq!(lead(0), ["-mark", "-icon-space", "-label"]);
    assert_eq!(lead(1), ["-mark-space", "-icon-space", "-label"]);
    assert_eq!(lead(2), ["-mark-space", "-icon", "-label"]);
    let checked = |index: usize| {
        let item = built.node.find(&NodeKey::new(format!("m-item-{index}"))).unwrap();
        item.state.checked
    };
    assert_eq!(
        [checked(0), checked(1), checked(2)],
        [Some(CheckState::On), Some(CheckState::Off), None]
    );
}
