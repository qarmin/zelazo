use zelazo_ir::{Dimension, Edges, Layer, LayoutStyle, Node, Position, Size};
use zelazo_layout::{EstimateMeasure, Layout, Point, layout_window};

fn absolute(key: &str, x: f32, y: f32, width: f32, height: f32) -> Node {
    Node::container(key).layout(LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(x),
            top: Some(y),
            ..Edges::default()
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    })
}

fn lay(root: &Node) -> Layout {
    let window = Size {
        width: 800.0,
        height: 600.0,
    };
    layout_window(root, window, &EstimateMeasure::default())
}

fn chain(layout: &Layout, x: f32, y: f32) -> Vec<&str> {
    layout
        .hit_chain(Point { x, y })
        .into_iter()
        .map(|node| node.key.as_str())
        .collect()
}

#[test]
fn a_modal_hides_everything_of_a_lower_layer_under_it_but_nothing_beside_it() {
    let screen = absolute("screen", 0.0, 0.0, 800.0, 600.0).child(absolute("button", 10.0, 10.0, 100.0, 40.0));
    let backdrop = absolute("backdrop", 0.0, 0.0, 800.0, 300.0)
        .layer(Layer::Modal)
        .child(absolute("card", 200.0, 100.0, 200.0, 100.0));
    let layout = lay(&Node::container("root").with_children([screen, backdrop]));
    assert_eq!(chain(&layout, 20.0, 20.0), ["backdrop"]);
    assert_eq!(chain(&layout, 250.0, 150.0), ["card", "backdrop"]);
    assert_eq!(chain(&layout, 20.0, 400.0), ["screen", "root"]);
}

#[test]
fn a_popup_hides_its_own_ancestors_and_a_tooltip_hides_nothing() {
    let popup = absolute("popup", 0.0, 50.0, 100.0, 100.0)
        .layer(Layer::Popup)
        .child(absolute("item", 0.0, 0.0, 100.0, 20.0));
    let field = absolute("field", 0.0, 0.0, 100.0, 40.0).child(popup);
    let tip = absolute("tip", 0.0, 0.0, 300.0, 300.0).layer(Layer::Tooltip);
    let layout = lay(&Node::container("root").with_children([field, absolute("under", 0.0, 60.0, 50.0, 50.0), tip]));
    assert_eq!(chain(&layout, 10.0, 55.0), ["tip", "item", "popup"]);
    assert_eq!(chain(&layout, 10.0, 10.0), ["tip", "field", "root"]);
}

#[test]
fn a_popup_in_a_dialog_is_above_the_rows_of_the_dialog_that_come_after_it() {
    let list = absolute("list", 0.0, 40.0, 100.0, 100.0)
        .layer(Layer::Popup)
        .child(absolute("item", 0.0, 0.0, 100.0, 20.0));
    let combo = absolute("combo", 0.0, 0.0, 100.0, 40.0).child(list);
    let later = absolute("later", 0.0, 50.0, 100.0, 40.0);
    let dialog = absolute("dialog", 0.0, 0.0, 400.0, 300.0)
        .layer(Layer::Modal)
        .with_children([combo, later]);
    let layout = lay(&Node::container("root").with_children([dialog]));
    assert_eq!(chain(&layout, 10.0, 50.0).first(), Some(&"item"));
}
