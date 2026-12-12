//! Leaves other than texts under a measure that reads only the node: an unchanged one is not solved again, and a
//! changed one only when it answers otherwise. A leaf is not asked one question twice in a frame.

use std::cell::RefCell;
use std::collections::BTreeMap;

use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Node, NodeKey, Position, Size, TreeChanges,
};
use zelazo_layout::{
    Available, EstimateMeasure, Layout, LayoutMemory, Measure, layout_window, layout_window_remembering,
};

fn at(x: f32, y: f32, width: Dimension, height: Dimension) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(x),
            top: Some(y),
            ..Edges::default()
        },
        size: Size { width, height },
        ..LayoutStyle::default()
    }
}

/// A spinner of twelve arcs turned by `turn`, in a box of fixed size, beside fifty rows of text.
fn page(turn: f32, size: Dimension) -> Node {
    let arcs = (0..12).map(|index| {
        let start = (turn + index as f32 * 30.0).to_radians();
        let points = vec![[20.0 + 18.0 * start.cos(), 20.0 + 18.0 * start.sin()], [20.0, 20.0]];
        Node::polyline(format!("arc-{index}"), points, 2.0).layout(at(0.0, 0.0, size, size))
    });
    Node::container("page")
        .child(
            Node::container("busy")
                .layout(at(10.0, 10.0, Dimension::Px(40.0), Dimension::Px(40.0)))
                .with_children(arcs),
        )
        .child(Node::container("rows").with_children((0..50).map(|index| Node::text(format!("row-{index}"), "a row"))))
}

fn frame(root: &Node, last: Option<&Node>, memory: &mut LayoutMemory) -> Layout {
    let viewport = Size {
        width: 800.0,
        height: 600.0,
    };
    let changes = last.map_or(TreeChanges::All, |last| TreeChanges::between(last, root));
    let measure = EstimateMeasure::default();
    let layout = layout_window_remembering(root, viewport, &measure, &BTreeMap::new(), 0, &changes, memory);
    let scratch = layout_window(root, viewport, &measure);
    for node in scratch.nodes() {
        let kept = layout.get(&node.key).map(|kept| (kept.rect, kept.max_scroll));
        assert_eq!(kept, Some((node.rect, node.max_scroll)), "{} as from scratch", node.key);
    }
    layout
}

#[test]
fn a_turning_arc_of_fixed_size_and_an_unchanged_leaf_leave_every_box_solved() {
    let mut memory = LayoutMemory::default();
    let first = page(0.0, Dimension::Px(40.0));
    assert!(frame(&first, None, &mut memory).stats.solved > 60);
    let same = page(0.0, Dimension::Px(40.0));
    assert_eq!(frame(&same, Some(&first), &mut memory).stats.solved, 1, "only the root");
    let turned = page(7.0, Dimension::Px(40.0));
    let layout = frame(&turned, Some(&same), &mut memory);
    assert_eq!(
        layout.stats.solved, 1,
        "the arcs answer as before: nothing is solved again"
    );
}

#[test]
fn an_arc_sized_by_its_points_is_solved_again_when_they_reach_further() {
    let mut memory = LayoutMemory::default();
    let first = page(0.0, Dimension::Auto);
    frame(&first, None, &mut memory);
    let turned = page(45.0, Dimension::Auto);
    let layout = frame(&turned, Some(&first), &mut memory);
    assert!(layout.stats.solved > 1, "another extent is another box");
    let width = layout.get(&NodeKey::new("arc-0")).map(|node| node.rect.width);
    assert!(width.is_some_and(|width| width > 30.0), "{width:?}");
}

#[test]
fn an_arc_that_overflows_its_fixed_box_is_solved_again_when_it_turns() {
    let mut memory = LayoutMemory::default();
    let first = page(0.0, Dimension::Px(10.0));
    frame(&first, None, &mut memory);
    let turned = page(45.0, Dimension::Px(10.0));
    let layout = frame(&turned, Some(&first), &mut memory);
    assert!(layout.stats.solved > 1, "how far it overflows is another");
}

type Question = (NodeKey, bool, Size<Option<f32>>, Available);

/// Notes every question, leaving out the height available, which the estimate does not read.
#[derive(Default)]
struct Asked(RefCell<Vec<Question>>);

impl Measure for Asked {
    fn measure(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> Size<f32> {
        self.0
            .borrow_mut()
            .push((node.key.clone(), false, known, available.width));
        EstimateMeasure::default().measure(node, known, available)
    }

    fn measure_width(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> f32 {
        self.0
            .borrow_mut()
            .push((node.key.clone(), true, known, available.width));
        EstimateMeasure::default().measure_width(node, known, available)
    }

    fn reads_available_height(&self) -> bool {
        false
    }
}

#[test]
fn a_label_in_a_button_in_a_wrapping_row_is_asked_each_question_once() {
    let button = |index: usize| {
        Node::container(format!("button-{index}"))
            .layout(LayoutStyle {
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(32.0),
                },
                padding: Edges {
                    left: 12.0,
                    right: 12.0,
                    top: 6.0,
                    bottom: 6.0,
                },
                justify: Justify::Center,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .child(Node::text(format!("label-{index}"), format!("button {index}")))
    };
    let full_width = Size {
        width: Dimension::Percent(100.0),
        height: Dimension::Auto,
    };
    let flow = Node::container("flow")
        .layout(LayoutStyle {
            wrap: true,
            gap: 6.0,
            size: full_width,
            ..LayoutStyle::default()
        })
        .with_children((0..40).map(button));
    let root = Node::container("page")
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            grow: 1.0,
            basis: Dimension::Px(0.0),
            size: full_width,
            ..LayoutStyle::default()
        })
        .child(flow);
    let measure = Asked::default();
    let viewport = Size {
        width: 400.0,
        height: 300.0,
    };
    let mut memory = LayoutMemory::default();
    layout_window_remembering(
        &root,
        viewport,
        &measure,
        &BTreeMap::new(),
        0,
        &TreeChanges::All,
        &mut memory,
    );
    let asked = measure.0.take();
    assert!(asked.len() >= 80, "{} questions", asked.len());
    for (index, question) in asked.iter().enumerate() {
        assert!(!asked[..index].contains(question), "{question:?} asked again");
    }
}

#[test]
fn an_empty_container_that_becomes_a_text_after_another_changed_node_is_measured() {
    let page = |first: &str, later: Node| {
        Node::container("page").with_children([
            Node::text("first", first),
            Node::container("between").child(Node::text("kept", "kept")),
            later,
        ])
    };
    let before = page("one", Node::container("later"));
    let after = page("two", Node::text("later", "a text long enough to take room"));
    let mut memory = LayoutMemory::default();
    frame(&before, None, &mut memory);
    let layout = frame(&after, Some(&before), &mut memory);
    assert!(
        layout
            .get(&NodeKey::from("later"))
            .is_some_and(|node| node.rect.width > 0.0)
    );
}
