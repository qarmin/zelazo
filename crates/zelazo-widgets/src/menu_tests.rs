use zelazo_ir::NodeKey;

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
    assert!(!node("m-item-0").destructive);
    assert!(node("m-item-1").destructive);
}
