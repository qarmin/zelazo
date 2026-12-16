use zelazo_ir::{Edges, Effects, Node, Position, Role, Style, TextDecoration, Token};
use zelazo_layout::Rect;
use zelazo_scene::{ChangeKind, Damage, Op, Part, diff};
use zelazo_theme::{Color, Theme, Typography};

use crate::*;

#[test]
fn building_twice_gives_identical_lists_and_hashes() {
    let tree = column([card("a", 100.0, 50.0), Node::text("t", "same")]);
    assert_eq!(scene(&tree).list, scene(&tree).list);
}

#[test]
fn identical_scenes_have_no_damage() {
    let tree = column([card("a", 100.0, 50.0), Node::text("t", "same")]);
    let result = diff(&scene(&tree).list, &scene(&tree).list);
    assert_eq!(result.damage, Damage::None);
    assert!(result.changes.is_empty());
}

#[test]
fn a_text_change_damages_only_that_texts_rect() {
    let before = column([card("a", 100.0, 50.0), Node::text("t", "old")]);
    let after = column([card("a", 100.0, 50.0), Node::text("t", "newer")]);
    let result = diff(&scene(&before).list, &scene(&after).list);
    assert_eq!(result.changes.len(), 1);
    assert_eq!(
        (result.changes[0].key.as_str(), result.changes[0].kind),
        ("t", ChangeKind::Changed)
    );
    // The rect of the text and as far past it as the ink of a glyph may reach, estimated without a `TextInk`.
    assert_eq!(result.damage, Damage::Regions(vec![Rect::new(-2.0, 46.0, 404.0, 24.0)]));
}

#[test]
fn a_decoration_goes_with_the_text_op_and_its_change_damages_that_text() {
    let text = |decoration| Node::text("t", "words").style(Style::default().text_decoration(decoration));
    let built = scene(&column([card("a", 100.0, 50.0), text(TextDecoration::UNDERLINE)]));
    let decorations: Vec<TextDecoration> = built
        .list
        .commands
        .iter()
        .filter_map(|command| match &command.op {
            Op::Text { decoration, .. } => Some(*decoration),
            _ => None,
        })
        .collect();
    assert_eq!(decorations, [TextDecoration::UNDERLINE]);
    for (before, after) in [
        (TextDecoration::NONE, TextDecoration::UNDERLINE),
        (TextDecoration::UNDERLINE, TextDecoration::LINE_THROUGH),
        (TextDecoration::LINE_THROUGH, TextDecoration::NONE),
    ] {
        let result = diff(
            &scene(&column([card("a", 100.0, 50.0), text(before)])).list,
            &scene(&column([card("a", 100.0, 50.0), text(after)])).list,
        );
        assert_eq!(result.changes.len(), 1, "{before:?} -> {after:?}");
        assert_eq!(
            (result.changes[0].key.as_str(), result.changes[0].kind),
            ("t", ChangeKind::Changed)
        );
    }
    let json = built.list.to_json().unwrap();
    assert!(json.contains("\"decoration\": {\n"), "{json}");
    assert_eq!(
        serde_json::from_str::<zelazo_scene::DisplayList>(&json).unwrap(),
        built.list
    );
}

#[test]
fn moving_a_node_damages_where_it_was_and_where_it_is() {
    let at = |x: f32| {
        Node::container("root").child(card("a", 20.0, 20.0).layout(with(|s| {
            s.position = Position::Absolute;
            s.inset = Edges {
                left: Some(x),
                top: Some(0.0),
                ..Edges::default()
            };
            s.size = px(20.0, 20.0);
        })))
    };
    let result = diff(&scene(&at(0.0)).list, &scene(&at(100.0)).list);
    let Damage::Regions(regions) = result.damage else {
        panic!("expected regions")
    };
    assert_eq!(regions.len(), 2, "{regions:?}");
    assert!(result.changes.iter().all(|c| c.kind == ChangeKind::Changed));
}

#[test]
fn adding_and_removing_nodes_is_reported_with_their_rects() {
    let one = column([card("a", 100.0, 50.0)]);
    let two = column([card("a", 100.0, 50.0), card("b", 100.0, 50.0)]);
    let added = diff(&scene(&one).list, &scene(&two).list);
    assert!(
        added
            .changes
            .iter()
            .all(|c| c.kind == ChangeKind::Added && c.key.as_str() == "b")
    );
    assert_eq!(added.changes.len(), 3);
    let Damage::Regions(regions) = added.damage else {
        panic!("expected regions")
    };
    assert!(regions.iter().all(|r| r.y >= 40.0), "{regions:?}");
    let removed = diff(&scene(&two).list, &scene(&one).list);
    assert!(removed.changes.iter().all(|c| c.kind == ChangeKind::Removed));
}

#[test]
fn a_changed_paint_order_damages_everything() {
    let ab = column([card("a", 100.0, 50.0), card("b", 100.0, 50.0)]);
    let ba = column([card("b", 100.0, 50.0), card("a", 100.0, 50.0)]);
    assert_eq!(diff(&scene(&ab).list, &scene(&ba).list).damage, Damage::Full);
}

#[test]
fn display_lists_round_trip_through_json() {
    let list = scene(&column([card("a", 100.0, 50.0), Node::text("t", "hi")])).list;
    let json = list.to_json().unwrap();
    assert_eq!(serde_json::from_str::<zelazo_scene::DisplayList>(&json).unwrap(), list);
}

fn text_of(built: &zelazo_scene::Scene, key: &str) -> (Color, Typography) {
    let command = built
        .list
        .commands
        .iter()
        .find(|c| c.key.as_str() == key)
        .unwrap_or_else(|| panic!("no command for {key}"));
    let Op::Text { color, typography, .. } = &command.op else {
        panic!("{key} is not text")
    };
    (*color, typography.clone())
}

#[test]
fn text_inherits_foreground_and_typography_from_the_nearest_ancestor() {
    let theme = Theme::dark();
    let button = Node::new("button", Role::Button).style(Style {
        foreground: Some(Token::new("color.on_accent")),
        typography: Some(Token::new("type.title")),
        ..Style::default()
    });
    let row = Node::container("row").child(Node::text("deep", "Save"));
    let override_row = Node::container("override")
        .style(Style {
            foreground: Some(Token::new("color.danger")),
            ..Style::default()
        })
        .child(Node::text("own", "Delete").style(Style {
            typography: Some(Token::new("type.mono")),
            ..Style::default()
        }));
    let built = scene(&column([button.child(row), override_row, Node::text("plain", "Plain")]));
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let (deep_color, deep_type) = text_of(&built, "deep");
    assert_eq!(deep_color, theme.color["on_accent"]);
    assert_eq!(deep_type, theme.typography["title"]);
    let (own_color, own_type) = text_of(&built, "own");
    assert_eq!(
        own_color, theme.color["danger"],
        "the foreground still comes from the parent"
    );
    assert_eq!(own_type, theme.typography["mono"], "the node's own typography wins");
    let (plain_color, plain_type) = text_of(&built, "plain");
    assert_eq!(
        (plain_color, plain_type),
        (theme.color["on_surface"], theme.typography["body"].clone()),
        "no ancestor sets anything"
    );
}

#[test]
fn fill_border_radius_and_elevation_are_not_inherited() {
    let filled = Node::container("card")
        .layout(with(|s| s.size = px(50.0, 20.0)))
        .style(Style {
            fill: Some(Token::new("color.accent")),
            border: Some(Token::new("color.border")),
            radius: Some(Token::new("radius.md")),
            effects: Effects {
                elevation: Some(Token::new("elevation.low")),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        });
    let built = scene(&column([filled.child(Node::text("label", "x"))]));
    let label_parts: Vec<Part> = built
        .list
        .commands
        .iter()
        .filter(|c| c.key.as_str() == "label")
        .map(|c| c.part)
        .collect();
    assert_eq!(label_parts, [Part::Content], "the label draws text only");
}

#[test]
fn a_bad_inherited_token_is_reported_where_it_is_declared_and_where_text_uses_it_but_not_elsewhere() {
    let parent = Node::container("parent")
        .style(Style {
            foreground: Some(Token::new("color.nope")),
            ..Style::default()
        })
        .with_children([
            Node::text("a", "a"),
            Node::container("box").layout(with(|s| s.size = px(5.0, 5.0))),
        ]);
    let built = scene(&column([parent]));
    let reported: Vec<String> = built
        .diagnostics
        .iter()
        .filter_map(|d| d.node.as_ref().map(std::string::ToString::to_string))
        .collect();
    assert_eq!(
        reported,
        ["root/parent", "root/parent/a"],
        "the box next to the text is not reported: {:?}",
        built.diagnostics
    );
}

#[test]
fn a_pixelated_image_node_asks_for_its_nearest_pixels() {
    let image = |key: &str, style: Style| {
        Node::image(key, "logo")
            .layout(with(|s| s.size = px(40.0, 30.0)))
            .style(style)
    };
    let root = column([
        image("sharp", Style::default().pixelated()),
        image("smooth", Style::default()),
    ]);
    let sampling: Vec<_> = scene(&root)
        .list
        .commands
        .iter()
        .filter_map(|command| match command.op {
            Op::Image { sampling, .. } => Some((command.key.as_str().to_owned(), sampling)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sampling,
        [
            ("sharp".to_owned(), zelazo_ir::Sampling::Nearest),
            ("smooth".to_owned(), zelazo_ir::Sampling::Linear)
        ]
    );
}
