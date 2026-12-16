use zelazo_ir::{Dimension, FlexDirection, Interaction, LayoutStyle, Node, NodeKey, Overflow, Role, Size};
use zelazo_layout::{EstimateMeasure, layout_window};
use zelazo_scene::{Part, Scene, build_scene_with};
use zelazo_theme::{Color, Theme};

fn list() -> Node {
    let rows = (0..50).map(|index| {
        Node::new(format!("row-{index}"), Role::ListItem).layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(20.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    });
    Node::new("list", Role::List)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(200.0),
            },
            overflow_y: Overflow::Scroll,
            ..LayoutStyle::default()
        })
        .with_children(rows)
}

fn scene(theme: &Theme, hover: Option<&str>) -> Scene {
    let root = Node::container("root")
        .layout(LayoutStyle::default())
        .with_children([list()]);
    let layout = layout_window(
        &root,
        Size {
            width: 300.0,
            height: 300.0,
        },
        &EstimateMeasure::default(),
    );
    let interaction = Interaction {
        hover: hover.map(NodeKey::new),
        ..Interaction::default()
    };
    build_scene_with(&root, &layout, theme, &interaction)
}

fn thumbs(scene: &Scene) -> usize {
    scene
        .list
        .commands
        .iter()
        .filter(|command| command.part == Part::VerticalScrollBar)
        .count()
}

#[test]
fn an_idle_color_hides_the_thumb_until_the_pointer_is_over_the_node_or_inside_it() {
    let mut theme = Theme::dark();
    assert_eq!(thumbs(&scene(&theme, None)), 1);
    theme
        .color
        .insert("scroll_bar_idle".into(), Color { r: 0, g: 0, b: 0, a: 0 });
    assert_eq!(thumbs(&scene(&theme, None)), 0);
    assert_eq!(thumbs(&scene(&theme, Some("row-3"))), 1);
    assert_eq!(thumbs(&scene(&theme, Some("list"))), 1);
}
