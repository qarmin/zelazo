use std::collections::BTreeMap;

use zelazo_ir::{
    Code, DataValue, Dimension, Edges, FlexDirection, LayoutStyle, Node, Overflow, Position, Size, TreeChanges,
};
use zelazo_layout::{EstimateMeasure, Layout, LayoutMemory, layout_window, layout_window_remembering};

const WINDOW: Size<f32> = Size {
    width: 800.0,
    height: 600.0,
};

fn sized(key: &str, width: f32, height: f32, edit: impl FnOnce(&mut LayoutStyle)) -> Node {
    let mut style = LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        direction: FlexDirection::Column,
        ..LayoutStyle::default()
    };
    edit(&mut style);
    Node::container(key).layout(style)
}

fn furthest_out(inner: Overflow, horizontal: bool) -> Vec<DataValue> {
    let inner = sized("inner", 100.0, 80.0, |s| {
        if horizontal {
            s.overflow_x = inner;
        } else {
            s.overflow_y = inner;
        }
    })
    .child(sized("deep", 400.0, 400.0, |_| {}));
    let outer = sized("outer", 100.0, 100.0, |_| {})
        .child(sized("tall", 100.0, 120.0, |_| {}))
        .child(inner);
    let root = Node::container("root").child(outer);
    named_by(&layout_window(&root, WINDOW, &EstimateMeasure::default()), "root/outer")
}

fn named_by(laid: &Layout, path: &str) -> Vec<DataValue> {
    let reported = laid.diagnostics.iter().filter(|d| d.code == Code::ContentOverflows);
    reported
        .filter(|d| d.node.as_ref().is_some_and(|at| at.to_string() == path))
        .filter_map(|d| d.data.get("furthest_out").cloned())
        .collect()
}

#[test]
fn a_descendant_cut_by_an_inner_box_is_not_named_as_the_furthest_out() {
    for overflow in [Overflow::Clip, Overflow::Scroll, Overflow::ScrollHidden] {
        for horizontal in [false, true] {
            assert_eq!(
                furthest_out(overflow, horizontal),
                [DataValue::Text("inner".to_owned())],
                "under a box clipping an axis, {overflow:?}: layout counts only that box, which reaches furthest down"
            );
        }
    }
    assert_eq!(
        furthest_out(Overflow::Visible, false),
        [DataValue::Text("deep".to_owned())],
        "an inner box that clips nothing lets its content reach out"
    );
}

/// A page that scrolls one way holds what reaches out of it the other way and, much further, the way it scrolls.
#[test]
fn a_box_that_scrolls_one_way_is_told_only_of_what_reaches_out_the_other_way() {
    let page = |scrolls_down: bool, last: f32| {
        let outer = sized("outer", 100.0, 100.0, |s| {
            if scrolls_down {
                s.overflow_y = Overflow::Scroll;
            } else {
                s.overflow_x = Overflow::Scroll;
                s.direction = FlexDirection::Row;
            }
        });
        let (long, out) = ((50.0, 900.0), (115.0, 30.0));
        let turned = |(width, height): (f32, f32)| if scrolls_down { (width, height) } else { (height, width) };
        let (long, out, last) = (turned(long), turned(out), turned((50.0, last)));
        Node::container("root").child(
            outer
                .child(sized("long", long.0, long.1, |_| {}))
                .child(sized("out", out.0, out.1, |_| {}))
                .child(sized("last", last.0, last.1, |_| {})),
        )
    };
    let measure = EstimateMeasure::default();
    for scrolls_down in [true, false] {
        let mut memory = LayoutMemory::default();
        let mut before: Option<Node> = None;
        for last in [30.0, 60.0, 90.0] {
            let root = page(scrolls_down, last);
            let changes = before
                .as_ref()
                .map_or(TreeChanges::All, |before| TreeChanges::between(before, &root));
            let kept = layout_window_remembering(&root, WINDOW, &measure, &BTreeMap::new(), 0, &changes, &mut memory);
            assert_eq!(named_by(&kept, "root/outer"), [DataValue::Text("out".to_owned())]);
            let told = kept.diagnostics.iter().find(|told| told.code == Code::ContentOverflows);
            let told = told.expect("a report");
            let (x, y) = if scrolls_down { (15.0, 0.0) } else { (0.0, 15.0) };
            assert_eq!(
                (told.data.get("overflow_x"), told.data.get("overflow_y")),
                (Some(&DataValue::Float(x)), Some(&DataValue::Float(y)))
            );
            assert_eq!(kept.diagnostics, layout_window(&root, WINDOW, &measure).diagnostics);
            before = Some(root);
        }
    }
}

#[test]
fn a_node_that_comes_deep_down_is_named_by_every_box_above_it_in_the_next_frame() {
    let pinned = |key: &str| {
        sized(key, 400.0, 400.0, |s| {
            s.position = Position::Absolute;
            s.inset = Edges {
                top: Some(0.0),
                left: Some(0.0),
                right: None,
                bottom: None,
            };
        })
    };
    let tree = |second: bool| {
        let inner = sized("inner", 100.0, 100.0, |_| {}).child(pinned("first"));
        let inner = if second { inner.child(pinned("second")) } else { inner };
        let middle = sized("middle", 100.0, 100.0, |_| {}).child(inner);
        Node::container("root").child(sized("outer", 100.0, 100.0, |_| {}).child(middle))
    };
    let measure = EstimateMeasure::default();
    let mut memory = LayoutMemory::default();
    let mut last: Option<Node> = None;
    for second in [false, true, false, true] {
        let root = tree(second);
        let changes = last
            .as_ref()
            .map_or(TreeChanges::All, |last| TreeChanges::between(last, &root));
        let kept = layout_window_remembering(&root, WINDOW, &measure, &BTreeMap::new(), 0, &changes, &mut memory);
        let culprit = if second { "second" } else { "first" };
        // Of two reaching as far, the later one is named; neither moves the outer box, which reports it anyway.
        assert_eq!(named_by(&kept, "root/outer"), [DataValue::Text(culprit.to_owned())]);
        assert_eq!(kept.diagnostics, layout_window(&root, WINDOW, &measure).diagnostics);
        last = Some(root);
    }
}

#[test]
fn a_box_that_widens_names_what_reaches_furthest_beyond_its_new_edge() {
    let tree = |width: f32| {
        let outer = sized("outer", width, 100.0, |_| {})
            .child(sized("a", 10.0, 10.0, |_| {}).child(sized("wide", 150.0, 10.0, |_| {})))
            .child(sized("b", 10.0, 10.0, |_| {}).child(sized("tall", 10.0, 120.0, |_| {})));
        Node::container("root").child(outer)
    };
    let measure = EstimateMeasure::default();
    let mut memory = LayoutMemory::default();
    let mut last: Option<Node> = None;
    for width in [100.0, 130.0, 100.0, 130.0] {
        let root = tree(width);
        let changes = last
            .as_ref()
            .map_or(TreeChanges::All, |last| TreeChanges::between(last, &root));
        let kept = layout_window_remembering(&root, WINDOW, &measure, &BTreeMap::new(), 0, &changes, &mut memory);
        // Neither grandchild moves: only the edge they are measured against does.
        let culprit = if width < 120.0 { "wide" } else { "tall" };
        assert_eq!(named_by(&kept, "root/outer"), [DataValue::Text(culprit.to_owned())]);
        assert_eq!(kept.diagnostics, layout_window(&root, WINDOW, &measure).diagnostics);
        last = Some(root);
    }
}
