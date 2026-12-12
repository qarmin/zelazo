//! The pointer's shape: a property of a node that everything inside it has too.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Cursor, Dimension, LayoutStyle, Role, Size};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, column, label, text_input};

struct Page;

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let handle = button(cx, "handle", "Drag me").on_press(()).cursor(Cursor::ColResize);
        let link = Element::new("link", Role::Group)
            .named("Documentation")
            .cursor(Cursor::Pointer)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(30.0),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(label("link-text", "Documentation"));
        column(
            cx,
            "page",
            Space::Md,
            [
                handle,
                link,
                label("plain", "Plain text"),
                text_input(cx, "name", "Name", "Ola").build().on_input(|_| ()),
                text_input(cx, "locked", "Locked", "x").disabled(true).build(),
                text_input(cx, "odd", "Odd", "y").build().cursor(Cursor::Crosshair),
            ],
        )
    }
}

#[test]
fn a_node_has_its_own_cursor_or_the_one_of_the_nearest_node_above_that_chose() {
    let mut h = Harness::new(Page).size(320, 320);
    assert_eq!(h.cursor(), Cursor::Arrow, "the pointer is nowhere");
    for (key, cursor) in [
        ("handle", Cursor::ColResize),
        ("link", Cursor::Pointer),
        ("link-text", Cursor::Pointer),
        ("plain", Cursor::Arrow),
        ("name", Cursor::Text),
        ("locked", Cursor::Arrow),
        ("odd", Cursor::Crosshair),
    ] {
        let point = h.rect(key).unwrap().center();
        h.hover((point.x, point.y)).unwrap();
        assert_eq!(h.cursor(), cursor, "over {key}");
    }
    h.pointer_leave();
    assert_eq!(h.cursor(), Cursor::Arrow);
}

#[test]
fn a_pressed_node_keeps_its_cursor_while_the_pointer_drags_away() {
    let mut h = Harness::new(Page).size(320, 320);
    h.press_down("handle").unwrap();
    let away = h.rect("name").unwrap().center();
    h.drag_to(away.x, away.y).unwrap();
    assert_eq!(h.cursor(), Cursor::ColResize);
    h.release((away.x, away.y)).unwrap();
    h.hover((away.x, away.y)).unwrap();
    assert_eq!(h.cursor(), Cursor::Text);
}

#[test]
fn the_tree_names_the_cursor_a_node_asks_for() {
    let mut h = Harness::new(Page).size(320, 320);
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let cursor = |key: &str| tree.nodes.iter().find(|node| node.key.as_str() == key).unwrap().cursor;
    assert_eq!(cursor("link"), Some(Cursor::Pointer));
    assert_eq!(cursor("link-text"), None, "inherited, not its own");
    let json = serde_json::to_value(&tree).unwrap();
    let link = json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["key"] == "link")
        .unwrap();
    assert_eq!(link["cursor"], "pointer");
}
