use zelazo_ir::{NodeKey, Primitive, TextContent, tokens::color};

use super::*;

fn shown_text(node: &zelazo_ir::Node, key: &str) -> (String, Option<String>) {
    let child = node.find(&NodeKey::new(key)).expect("text child");
    let Primitive::Text(TextContent::Literal(text)) = &child.kind else {
        panic!("not text")
    };
    (
        text.clone(),
        child.style.foreground.as_ref().map(|t| t.as_str().to_owned()),
    )
}

#[test]
fn the_value_is_the_node_value_and_the_shown_text() {
    let cx = ViewCx::default();
    let built = text_input(&cx, "name", "Name", "Ola").build::<u8>().build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    assert_eq!(built.node.state.value, Some(Value::Text("Ola".into())));
    assert_eq!(built.node.name, Some("Name".into()));
    assert_eq!(
        shown_text(&built.node, "name-text"),
        ("Ola".to_owned(), Some(color::ON_SURFACE.to_owned()))
    );
}

#[test]
fn an_empty_field_shows_its_placeholder_in_the_muted_color_but_keeps_an_empty_value() {
    let cx = ViewCx::default();
    let node = text_input(&cx, "name", "Name", "")
        .placeholder("Your name")
        .build::<u8>()
        .build()
        .node;
    assert_eq!(node.state.value, Some(Value::Text(String::new())));
    assert_eq!(
        shown_text(&node, "name-text"),
        ("Your name".to_owned(), Some(color::ON_SURFACE_MUTED.to_owned()))
    );
    let filled = text_input(&cx, "name", "Name", "x")
        .placeholder("Your name")
        .build::<u8>()
        .build()
        .node;
    assert_eq!(shown_text(&filled, "name-text").0, "x");
}

#[test]
fn a_masked_field_shows_a_dot_for_every_character_and_keeps_the_text_as_its_value() {
    let cx = ViewCx::default();
    let node = text_input(&cx, "pin", "PIN", "zażółć")
        .masked(true)
        .placeholder("Password")
        .build::<u8>()
        .build()
        .node;
    assert_eq!(node.state.value, Some(Value::Text("zażółć".into())));
    assert_eq!(shown_text(&node, "pin-text").0, "\u{2022}".repeat(6));
    let empty = text_input(&cx, "pin", "PIN", "")
        .masked(true)
        .placeholder("Password")
        .build::<u8>()
        .build()
        .node;
    assert_eq!(shown_text(&empty, "pin-text").0, "Password");
}

#[test]
fn a_look_of_its_own_gives_the_field_its_box_its_letters_and_its_room() {
    let cx = ViewCx::default();
    let look = FieldLook {
        style: Style {
            fill: Some("#101010".into()),
            ..Style::default()
        },
        typography: "type.title".into(),
        text: "#ff0000".into(),
        padding: Edges::symmetric(0.0, 10.0),
        height: 40.0,
        ..FieldLook::default()
    };
    let node = text_input(&cx, "n", "N", "v").look(look).build::<u8>().build().node;
    assert_eq!(node.style.fill, Some("#101010".into()));
    assert_eq!(node.style.border, None);
    assert_eq!(node.layout.min_size.height, Dimension::Px(40.0));
    assert_eq!(node.layout.padding.left, 10.0);
    let text = node.find(&NodeKey::new("n-text")).expect("the text");
    assert_eq!(text.style.typography, Some("type.title".into()));
    assert_eq!(text.style.foreground, Some("#ff0000".into()));
}

#[test]
fn a_disabled_field_is_flagged_and_muted() {
    let cx = ViewCx::default();
    let node = text_input(&cx, "n", "N", "v").disabled(true).build::<u8>().build().node;
    assert!(node.state.disabled);
    assert_eq!(
        node.style.foreground.as_ref().map(zelazo_ir::Token::as_str),
        Some(color::ON_SURFACE_MUTED)
    );
}
