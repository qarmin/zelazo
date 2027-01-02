use zelazo_ir::{
    Code, DataValue, Dimension, Display, Edges, FlexDirection, Layer, LayoutStyle, MAX_DEPTH, Node, NodeKey, NodeMark,
    Overflow, Position, Primitive, Role, Size, Style,
};
use zelazo_layout::{EstimateMeasure, Layout, Point, Rect, layout_window};

mod scrolling;

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

fn with(edit: impl FnOnce(&mut LayoutStyle)) -> LayoutStyle {
    let mut style = LayoutStyle::default();
    edit(&mut style);
    style
}

fn sized(key: &str, width: f32, height: f32) -> Node {
    Node::container(key).layout(with(|s| {
        s.size = px(width, height);
        s.shrink = 0.0;
    }))
}

fn absolute(key: &str, x: f32, y: f32, width: f32, height: f32) -> Node {
    Node::container(key).layout(with(|s| {
        s.position = Position::Absolute;
        s.inset = Edges {
            left: Some(x),
            top: Some(y),
            ..Edges::default()
        };
        s.size = px(width, height);
    }))
}

fn filled(node: Node) -> Node {
    node.style(Style {
        fill: Some("color.surface".into()),
        ..Style::default()
    })
}

fn lay(root: &Node) -> Layout {
    layout_window(
        root,
        Size {
            width: 800.0,
            height: 600.0,
        },
        &EstimateMeasure::default(),
    )
}

fn rect(layout: &Layout, key: &str) -> Rect {
    layout
        .get(&NodeKey::new(key))
        .unwrap_or_else(|| panic!("no node {key}"))
        .rect
}

#[test]
fn an_unsized_root_fills_the_viewport() {
    assert_eq!(
        rect(&lay(&Node::container("root")), "root"),
        Rect::new(0.0, 0.0, 800.0, 600.0)
    );
}

#[test]
fn row_with_padding_and_gap_places_children_in_order() {
    let root = Node::container("root")
        .layout(with(|s| {
            s.padding = Edges::all(10.0);
            s.gap = 5.0;
        }))
        .with_children([sized("a", 100.0, 50.0), sized("b", 60.0, 30.0)]);
    let layout = lay(&root);
    assert_eq!(rect(&layout, "a"), Rect::new(10.0, 10.0, 100.0, 50.0));
    assert_eq!(rect(&layout, "b"), Rect::new(115.0, 10.0, 60.0, 30.0));
}

#[test]
fn a_growing_child_takes_the_remaining_space_of_a_column() {
    let body = Node::container("body").layout(with(|s| s.grow = 1.0));
    let root = Node::container("root")
        .layout(with(|s| s.direction = FlexDirection::Column))
        .with_children([
            Node::container("header").layout(with(|s| {
                s.size = Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(50.0),
                };
                s.shrink = 0.0;
            })),
            body,
            sized("footer", 0.0, 30.0),
        ]);
    let layout = lay(&root);
    assert_eq!(rect(&layout, "header"), Rect::new(0.0, 0.0, 800.0, 50.0));
    assert_eq!(rect(&layout, "body"), Rect::new(0.0, 50.0, 800.0, 520.0));
    assert_eq!(rect(&layout, "footer").y, 570.0);
}

#[test]
fn percentages_and_absolute_insets_resolve_against_the_parent() {
    let half = Node::container("half").layout(with(|s| {
        s.size = Size {
            width: Dimension::Percent(50.0),
            height: Dimension::Px(10.0),
        };
        s.shrink = 0.0;
    }));
    let badge = Node::container("badge").layout(with(|s| {
        s.position = Position::Absolute;
        s.inset = Edges {
            right: Some(5.0),
            top: Some(7.0),
            ..Edges::default()
        };
        s.size = px(20.0, 20.0);
    }));
    let panel = sized("panel", 200.0, 100.0).child(badge);
    let layout = lay(&Node::container("root")
        .layout(with(|s| s.direction = FlexDirection::Column))
        .with_children([half, panel]));
    assert_eq!(rect(&layout, "half").width, 400.0);
    assert_eq!(rect(&layout, "badge"), Rect::new(175.0, 17.0, 20.0, 20.0));
}

#[test]
fn text_is_measured_and_wraps_to_the_available_width() {
    let column = with(|s| {
        s.direction = FlexDirection::Column;
        s.align_items = zelazo_ir::Align::Start;
    });
    let narrow = Node::container("narrow")
        .layout(LayoutStyle {
            size: px(64.0, 100.0),
            ..column.clone()
        })
        .child(Node::text("copy", "aaa bbb ccc ddd"));
    let wide = Node::container("wide")
        .layout(column)
        .child(Node::text("line", "hello"));
    let layout = lay(&Node::container("root")
        .layout(with(|s| s.direction = FlexDirection::Column))
        .with_children([narrow, wide]));
    assert_eq!(rect(&layout, "copy").width, 56.0);
    assert_eq!(rect(&layout, "copy").height, 32.0);
    assert_eq!(
        (rect(&layout, "line").width, rect(&layout, "line").height),
        (40.0, 16.0)
    );
    assert!(layout.stats.measured_leaves >= 2);
    assert_eq!(layout.stats.nodes, 5);
}

#[test]
fn hidden_nodes_and_their_subtrees_are_invisible_and_unpainted() {
    let hidden = Node::container("hidden")
        .layout(with(|s| s.display = Display::Hidden))
        .child(sized("inside", 50.0, 50.0));
    let layout = lay(&Node::container("root").child(hidden).child(sized("shown", 50.0, 50.0)));
    let inside = layout.get(&NodeKey::new("inside")).unwrap();
    assert!(!layout.get(&NodeKey::new("hidden")).unwrap().visible && !inside.visible);
    assert_eq!(inside.z, 0);
    let painted: Vec<&str> = layout.paint_order().map(|n| n.key.as_str()).collect();
    assert_eq!(painted, ["root", "shown"]);
}

#[test]
fn a_clipping_parent_limits_what_its_children_show_and_what_they_hit() {
    let clipper = sized("clipper", 100.0, 100.0).layout(with(|s| {
        s.size = px(100.0, 100.0);
        s.overflow_x = Overflow::Clip;
        s.overflow_y = Overflow::Clip;
    }));
    let layout = lay(&Node::container("root").child(clipper.child(sized("big", 200.0, 200.0))));
    let big = layout.get(&NodeKey::new("big")).unwrap();
    assert_eq!(big.rect, Rect::new(0.0, 0.0, 200.0, 200.0));
    assert_eq!(big.clip, Some(Rect::new(0.0, 0.0, 100.0, 100.0)));
    assert_eq!(big.visible_rect(), Some(Rect::new(0.0, 0.0, 100.0, 100.0)));
    assert_eq!(layout.hit_test(Point { x: 50.0, y: 50.0 }).unwrap().key.as_str(), "big");
    assert_eq!(
        layout.hit_test(Point { x: 150.0, y: 50.0 }).unwrap().key.as_str(),
        "root"
    );
}

#[test]
fn a_clipping_node_keeps_its_children_off_its_border_however_wide() {
    let clip_of = |style: Style| {
        let clipper = sized("clipper", 100.0, 100.0)
            .layout(with(|s| {
                s.size = px(100.0, 100.0);
                s.overflow_x = Overflow::Clip;
                s.overflow_y = Overflow::Clip;
            }))
            .style(style);
        let layout = lay(&Node::container("root").child(clipper.child(sized("big", 200.0, 200.0))));
        layout.get(&NodeKey::new("big")).unwrap().clip
    };
    let bordered = Style {
        border: Some("color.border".into()),
        ..Style::default()
    };
    assert_eq!(clip_of(bordered.clone()), Some(Rect::new(1.0, 1.0, 98.0, 98.0)));
    assert_eq!(
        clip_of(bordered.border_width(3.0)),
        Some(Rect::new(3.0, 3.0, 94.0, 94.0))
    );
    // A width without a border color paints nothing, so it takes no room.
    assert_eq!(
        clip_of(Style::default().border_width(3.0)),
        Some(Rect::new(0.0, 0.0, 100.0, 100.0))
    );
}

#[test]
fn a_popup_escapes_the_clip_of_its_ancestors_and_paints_above_later_siblings() {
    let clipper = sized("clipper", 100.0, 100.0).layout(with(|s| {
        s.size = px(100.0, 100.0);
        s.overflow_x = Overflow::Clip;
        s.overflow_y = Overflow::Clip;
    }));
    let popup =
        filled(absolute("popup", 0.0, 0.0, 300.0, 40.0).layer(Layer::Popup)).child(sized("popup_item", 300.0, 20.0));
    let layout = lay(&Node::container("root").with_children([clipper.child(popup), sized("later", 50.0, 50.0)]));
    let popup_node = layout.get(&NodeKey::new("popup")).unwrap();
    assert_eq!(popup_node.clip, None);
    assert_eq!(layout.get(&NodeKey::new("popup_item")).unwrap().layer, Layer::Popup);
    assert!(popup_node.z > layout.get(&NodeKey::new("later")).unwrap().z);
    assert_eq!(
        layout.hit_test(Point { x: 250.0, y: 10.0 }).unwrap().key.as_str(),
        "popup_item"
    );
}

#[test]
fn paint_order_is_layer_first_then_document_order() {
    let modal = absolute("modal", 0.0, 0.0, 10.0, 10.0).layer(Layer::Modal);
    let tooltip = absolute("tip", 0.0, 0.0, 10.0, 10.0).layer(Layer::Tooltip);
    let layout = lay(&Node::container("root").with_children([tooltip, modal, sized("plain", 10.0, 10.0)]));
    let painted: Vec<&str> = layout.paint_order().map(|n| n.key.as_str()).collect();
    assert_eq!(painted, ["root", "plain", "modal", "tip"]);
    let zs: Vec<usize> = layout.paint_order().map(|n| n.z).collect();
    assert_eq!(zs, [1, 2, 3, 4]);
}

#[test]
fn hit_chain_lists_everything_under_the_point_topmost_first() {
    let layout = lay(&Node::container("root").child(sized("card", 100.0, 100.0).child(sized("button", 40.0, 20.0))));
    let chain: Vec<&str> = layout
        .hit_chain(Point { x: 10.0, y: 10.0 })
        .into_iter()
        .map(|n| n.key.as_str())
        .collect();
    assert_eq!(chain, ["button", "card", "root"]);
    assert!(layout.hit_chain(Point { x: 900.0, y: 10.0 }).is_empty());
}

#[test]
fn covered_by_names_the_opaque_node_painted_over_another() {
    let layout = lay(&Node::container("root").with_children([
        filled(absolute("under", 0.0, 0.0, 100.0, 100.0)).child(absolute("under_child", 10.0, 10.0, 20.0, 20.0)),
        filled(absolute("over", 50.0, 50.0, 100.0, 100.0)),
        absolute("ghost", 0.0, 0.0, 100.0, 100.0),
    ]));
    let covers = layout.covers();
    let under = layout.get(&NodeKey::new("under")).unwrap();
    assert_eq!(covers.over(under).map(|n| n.key.as_str()), Some("over"));
    assert_eq!(covers.over(layout.get(&NodeKey::new("over")).unwrap()), None);
    assert_eq!(
        covers.over(layout.get(&NodeKey::new("under_child")).unwrap()),
        None,
        "an ancestor is not an occluder, and over is elsewhere"
    );
}

#[test]
fn among_many_nodes_the_topmost_cover_of_each_is_found() {
    let place = |seed: usize| ((seed * 37 % 101) as f32 * 6.0, (seed * 53 % 97) as f32 * 5.0);
    let boxes = (0..400).map(|at| {
        let (x, y) = place(at);
        let node = absolute(&format!("box{at}"), x, y, 30.0, 20.0);
        let node = if at % 3 == 0 { node } else { filled(node) };
        node.child(filled(absolute(&format!("inner{at}"), 25.0, 5.0, 30.0, 20.0)))
    });
    let layout = lay(&Node::container("root").with_children(boxes));
    let holds = |around: usize, mut of: usize| {
        while let Some(parent) = layout.nodes()[of].parent {
            if parent == around {
                return true;
            }
            of = parent;
        }
        false
    };
    let covers = layout.covers();
    let mut covered = 0;
    for node in layout.nodes() {
        let slow = layout.nodes().iter().filter(|other| {
            let meets = other.visible_rect().zip(node.visible_rect());
            other.opaque
                && other.z > node.z
                && meets.is_some_and(|(a, b)| a.intersect(b).is_some())
                && !holds(node.index, other.index)
                && !holds(other.index, node.index)
        });
        let topmost = slow.max_by_key(|other| other.z).map(|other| &other.key);
        assert_eq!(covers.over(node).map(|other| &other.key), topmost, "{}", node.key);
        covered += usize::from(topmost.is_some());
    }
    assert!(covered > 300, "only {covered} are covered");
}

#[test]
fn paths_carry_keys_and_child_indices() {
    let layout = lay(&Node::container("root")
        .child(sized("a", 1.0, 1.0))
        .child(sized("b", 1.0, 1.0).child(sized("c", 1.0, 1.0))));
    let c = layout.get(&NodeKey::new("c")).unwrap();
    assert_eq!(c.path.to_string(), "root/b/c");
    assert_eq!(c.path.idx(), &[1, 0]);
    assert_eq!(c.parent, Some(2));
    assert_eq!(layout.at(c.index).unwrap().key, c.key);
}

#[test]
fn content_that_overflows_a_visible_box_is_reported_unless_it_clips_or_scrolls() {
    let leaky = |overflow| {
        Node::container("box")
            .layout(with(|s| {
                s.size = px(50.0, 50.0);
                s.overflow_x = overflow;
            }))
            .child(sized("wide", 100.0, 20.0))
    };
    let found = lay(&Node::container("root").child(leaky(Overflow::Visible))).diagnostics;
    let issue = found
        .iter()
        .find(|d| d.code == Code::ContentOverflows)
        .expect("reported");
    assert_eq!(issue.data["overflow_x"], DataValue::Float(50.0));
    assert_eq!(issue.node.as_ref().unwrap().to_string(), "root/box");
    assert_eq!(issue.data["furthest_out"], DataValue::Text("wide".to_owned()));
    assert!(
        issue
            .message
            .contains("furthest out: wide (100x20 at 0,0, 50px past the edge)"),
        "{}",
        issue.message
    );
    for overflow in [Overflow::Clip, Overflow::Scroll] {
        assert!(
            !lay(&Node::container("root").child(leaky(overflow)))
                .diagnostics
                .has(Code::ContentOverflows)
        );
    }
}

#[test]
fn a_node_that_overhangs_does_not_make_the_boxes_around_it_overflow_and_other_content_still_does() {
    let badge = |overhangs: bool| {
        let mut badge = sized("badge", 30.0, 16.0)
            .layout(with(|s| {
                s.size = px(30.0, 16.0);
                s.position = Position::Absolute;
                s.inset.left = Some(12.0);
                s.inset.top = Some(-2.0);
            }))
            .child(sized("count", 30.0, 16.0));
        badge.marks.set(NodeMark::Overhangs, overhangs);
        badge
    };
    let row = |overhangs: bool, wide: f32| {
        Node::container("root").child(
            Node::container("row")
                .layout(with(|s| s.size = px(60.0, 24.0)))
                .child(sized("icon", 24.0, 24.0).child(badge(overhangs)))
                .child(sized("other", wide, 24.0).layout(with(|s| {
                    s.size = px(wide, 24.0);
                    s.shrink = 0.0;
                }))),
        )
    };
    let reported = |node: &Node| -> Vec<(String, DataValue)> {
        lay(node)
            .diagnostics
            .iter()
            .filter(|d| d.code == Code::ContentOverflows)
            .map(|d| (d.node.as_ref().unwrap().to_string(), d.data["furthest_out"].clone()))
            .collect()
    };
    let text = |key: &str| DataValue::Text(key.to_owned());
    assert_eq!(
        reported(&row(false, 10.0)),
        [("root/row/icon".to_owned(), text("count"))]
    );
    assert_eq!(reported(&row(true, 10.0)), []);
    assert_eq!(reported(&row(true, 50.0)), [("root/row".to_owned(), text("other"))]);
}

#[test]
fn a_popup_deeper_in_a_visible_box_does_not_make_it_overflow() {
    let boxed = |layer| {
        Node::container("root").child(
            Node::container("box")
                .layout(with(|s| s.size = px(50.0, 50.0)))
                .child(sized("spin", 50.0, 50.0).child(sized("wheel", 50.0, 120.0).layer(layer))),
        )
    };
    let found = |layer| {
        lay(&boxed(layer))
            .diagnostics
            .iter()
            .filter(|d| d.code == Code::ContentOverflows)
            .map(|d| d.node.as_ref().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(found(Layer::Popup), Vec::<String>::new());
    assert!(found(Layer::Base).contains(&"root/box".to_owned()));
}

#[test]
fn a_scroll_container_reports_how_far_it_can_scroll() {
    let list = Node::container("list").layout(with(|s| {
        s.direction = FlexDirection::Column;
        s.size = px(100.0, 100.0);
        s.overflow_y = Overflow::Scroll;
    }));
    let layout = lay(
        &Node::container("root").child(list.with_children((0..3).map(|i| sized(&format!("row{i}"), 100.0, 100.0))))
    );
    let list = layout.get(&NodeKey::new("list")).unwrap();
    assert_eq!(list.max_scroll.height, 200.0);
    assert_eq!(list.max_scroll.width, 0.0);
    assert!(layout.diagnostics.is_empty(), "{:?}", layout.diagnostics);
}

#[test]
fn media_without_a_size_is_reported() {
    let mut image = Node::new("logo", Role::Image);
    image.kind = Primitive::Image("logo.png".into());
    let found = lay(&Node::container("root").child(image)).diagnostics;
    assert!(found.has(Code::ZeroSizedMedia));
}

#[test]
fn bad_input_becomes_diagnostics_not_panics() {
    let measure = EstimateMeasure::default();
    for viewport in [
        Size {
            width: 0.0,
            height: 100.0,
        },
        Size {
            width: f32::NAN,
            height: 100.0,
        },
        Size {
            width: 100.0,
            height: -1.0,
        },
    ] {
        let layout = layout_window(&Node::container("root"), viewport, &measure);
        assert!(layout.diagnostics.has(Code::InvalidViewport) && layout.nodes().is_empty());
    }
    let nan = Node::container("root").child(Node::container("bad").layout(with(|s| s.gap = f32::NAN)));
    let layout = lay(&nan);
    assert!(layout.diagnostics.has(Code::NonFiniteNumber));
    assert_eq!(layout.nodes().len(), 2, "the rest of the tree is still laid out");
}

#[test]
fn trees_deeper_than_the_supported_limit_are_refused_without_overflowing_the_stack() {
    let chain = |levels: usize| {
        (0..levels).fold(Node::container("leaf"), |inner, i| {
            Node::container(format!("n{i}")).child(inner)
        })
    };
    let layout = lay(&chain(200));
    assert!(layout.diagnostics.has(Code::TreeTooDeep) && layout.nodes().is_empty());
    let at_limit = lay(&chain(MAX_DEPTH));
    assert!(!at_limit.diagnostics.has(Code::TreeTooDeep));
    assert!(lay(&chain(MAX_DEPTH + 1)).diagnostics.has(Code::TreeTooDeep));
}

#[test]
fn duplicate_keys_resolve_to_the_first_node() {
    let layout = lay(&Node::container("root").with_children([sized("same", 10.0, 10.0), sized("same", 20.0, 20.0)]));
    assert_eq!(layout.get(&NodeKey::new("same")).unwrap().rect.width, 10.0);
    assert_eq!(layout.nodes().len(), 3);
    assert!(!layout.has_unique_keys());
    assert!(lay(&Node::container("root").child(sized("other", 1.0, 1.0))).has_unique_keys());
}

#[test]
fn layout_is_deterministic_and_serializes_without_hash_map_noise() {
    let tree = Node::container("root")
        .layout(with(|s| s.gap = 3.0))
        .with_children((0..20).map(|i| Node::text(format!("t{i}"), "some words to wrap around")));
    let (first, second) = (lay(&tree), lay(&tree));
    assert_eq!(first, second);
    assert_eq!(
        serde_json::to_string(&first).unwrap(),
        serde_json::to_string(&second).unwrap()
    );
}

#[test]
fn twenty_thousand_siblings_lay_out() {
    let root = Node::container("root")
        .layout(with(|s| s.direction = FlexDirection::Column))
        .with_children((0..20_000).map(|i| sized(&format!("row{i}"), 100.0, 10.0)));
    let layout = lay(&root);
    assert_eq!(layout.nodes().len(), 20_001);
    assert_eq!(rect(&layout, "row19999").y, 199_990.0);
}
