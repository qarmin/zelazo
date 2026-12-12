use std::path::PathBuf;

use zelazo_ir::{
    CheckState, Document, Edges, Effects, EventKind, FlexDirection, Layer, LayoutStyle, Node, Role, State, Style,
    Value, validate,
};

fn settings_document() -> Document {
    let column = LayoutStyle {
        direction: FlexDirection::Column,
        gap: 8.0,
        padding: Edges::all(16.0),
        ..LayoutStyle::default()
    };
    let form = Node::container("form").layout(column).with_children([
        Node::text("title", "Settings").role(Role::Heading),
        Node::new("name", Role::TextInput)
            .named("Name")
            .listening(EventKind::Change)
            .state(State {
                value: Some(Value::Text("Alice".into())),
                ..State::default()
            }),
        Node::new("dark_mode", Role::Switch)
            .named("Dark mode")
            .listening(EventKind::Press)
            .state(State {
                checked: Some(CheckState::On),
                ..State::default()
            }),
        Node::new("volume", Role::Slider)
            .named("Volume")
            .listening(EventKind::Change)
            .state(State {
                value: Some(Value::Number(0.25)),
                ..State::default()
            }),
        Node::new("save", Role::Button)
            .listening(EventKind::Press)
            .style(Style {
                effects: Effects {
                    variant: Some("primary".into()),
                    ..Effects::default()
                }
                .into(),
                ..Style::default()
            })
            .child(Node::text("save_label", "Save")),
    ]);
    let toast = Node::new("toast", Role::Tooltip)
        .layer(Layer::Tooltip)
        .child(Node::text("toast_text", "Saved"));
    Document::single(Node::container("root").child(form).child(toast))
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/settings_v1.json")
}

#[test]
fn settings_document_matches_the_stored_format_v1_file_and_still_parses() {
    let json = settings_document().to_json().unwrap();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(golden_path(), format!("{json}\n")).unwrap();
    }
    let stored = std::fs::read_to_string(golden_path()).unwrap();
    assert_eq!(
        stored.trim_end(),
        json,
        "run with UPDATE_GOLDEN=1 only for a deliberate, additive format change"
    );
    let parsed = Document::from_json(&stored).unwrap();
    assert_eq!(parsed, settings_document());
    assert!(validate(&parsed).is_empty());
}
