use std::path::PathBuf;

use zelazo_ir::{Dimension, Edges, Effects, FlexDirection, LayoutStyle, Node, Role, Size, Style};
use zelazo_layout::{EstimateMeasure, layout_window};
use zelazo_scene::build_scene;
use zelazo_theme::Theme;

fn settings_form() -> Node {
    let column = LayoutStyle {
        direction: FlexDirection::Column,
        gap: 8.0,
        padding: Edges::all(16.0),
        ..LayoutStyle::default()
    };
    let panel = Style {
        fill: Some("color.surface".into()),
        border: Some("color.border".into()),
        radius: Some("radius.md".into()),
        effects: Effects {
            elevation: Some("elevation.low".into()),
            ..Effects::default()
        }
        .into(),
        ..Style::default()
    };
    let button = Style {
        fill: Some("color.accent".into()),
        foreground: Some("color.on_accent".into()),
        radius: Some("radius.sm".into()),
        ..Style::default()
    };
    let button_layout = LayoutStyle {
        padding: Edges::symmetric(6.0, 12.0),
        ..LayoutStyle::default()
    };
    let heading = Style {
        typography: Some("type.heading".into()),
        ..Style::default()
    };
    Node::container("root").layout(column).child(
        Node::container("panel")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(320.0),
                    height: Dimension::Auto,
                },
                padding: Edges::all(12.0),
                gap: 8.0,
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .style(panel)
            .with_children([
                Node::text("title", "Settings").role(Role::Heading).style(heading),
                Node::text("hint", "Changes apply immediately"),
                Node::new("save", Role::Button)
                    .layout(button_layout)
                    .style(button)
                    .child(Node::text("save_label", "Save")),
            ]),
    )
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/settings_scene.json")
}

#[test]
fn the_settings_form_scene_matches_the_stored_snapshot() {
    let root = settings_form();
    let layout = layout_window(
        &root,
        Size {
            width: 480.0,
            height: 320.0,
        },
        &EstimateMeasure::default(),
    );
    let built = build_scene(&root, &layout, &Theme::dark());
    assert!(
        layout.diagnostics.is_empty() && built.diagnostics.is_empty(),
        "{:?} {:?}",
        layout.diagnostics,
        built.diagnostics
    );
    let json = built.list.to_json().unwrap();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(golden_path(), format!("{json}\n")).unwrap();
    }
    let stored = std::fs::read_to_string(golden_path()).unwrap();
    assert_eq!(
        stored.trim_end(),
        json,
        "run with UPDATE_GOLDEN=1 only for a deliberate change of painting, layout or the dark theme"
    );
}
