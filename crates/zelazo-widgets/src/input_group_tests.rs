use zelazo_ir::tokens::color;

use super::*;
use crate::text_input;

fn group(value: &str, change: impl FnOnce(InputGroup<'_, u8>) -> InputGroup<'_, u8>) -> Node {
    let cx = ViewCx::default();
    let field = text_input(&cx, "price", "Price", value).build::<u8>();
    let built = change(input_group(&cx, field)).build().build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    built.node
}

#[test]
fn the_box_takes_the_look_of_the_field_and_the_field_keeps_only_its_text() {
    let node = group("5", |group| group.prefix("$").suffix("a month"));
    assert_eq!(node.key.as_str(), "price-group");
    assert_eq!(node.style.border, Some(color::BORDER.into()));
    assert_eq!(node.forward_focus.as_deref(), Some(&NodeKey::new("price")));
    let order: Vec<&str> = node.children.iter().map(|child| child.key.as_str()).collect();
    assert_eq!(order, ["price-prefix", "price", "price-suffix"]);
    let field = &node.children[1];
    assert_eq!((&field.style.fill, &field.style.border), (&None, &None));
}

#[test]
fn a_neighbor_stands_as_far_from_the_edge_as_the_text_of_a_field() {
    let node = group("5", |group| group.prefix("$"));
    let field = &node.children[1];
    assert_eq!(node.layout.padding.left, field.layout.padding.left);
    assert_eq!(node.layout.padding.right, 0.0, "the field has its own there");
}

#[test]
fn the_cross_is_a_button_only_while_there_is_a_text_and_leaves_its_room() {
    let cross = |value: &str| {
        let node = group(value, |group| group.clear_button("Clear", 1));
        let cross = node.find(&NodeKey::new("price-clear")).expect("its room").clone();
        (cross.role, cross.layout.size)
    };
    let (shown, hidden) = (cross("5"), cross(""));
    assert_eq!((shown.0, hidden.0), (Role::Button, Role::Group));
    assert_eq!(shown.1, hidden.1);
}

#[test]
fn a_field_that_cannot_be_changed_has_no_cross() {
    let cx = ViewCx::default();
    for field in [
        text_input(&cx, "a", "A", "x").read_only(true),
        text_input(&cx, "a", "A", "x").disabled(true),
    ] {
        let node = input_group(&cx, field.build::<u8>())
            .clear_button("Clear", 1)
            .build()
            .build()
            .node;
        assert_eq!(node.find(&NodeKey::new("a-clear")).unwrap().role, Role::Group);
    }
}
