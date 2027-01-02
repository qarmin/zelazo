use std::{collections::BTreeMap, sync::Arc};

use zelazo_ir::{Dimension, LayoutStyle, Node, NodeKey, NodeMark, Size, TreeChanges};
use zelazo_layout::{EstimateMeasure, Layout, LayoutMemory, layout_window_remembering, layout_window_scrolled};

use crate::*;

#[test]
fn a_new_epoch_measures_again() {
    let mut random = Random(7);
    let mut next_key = 0;
    let spec = random_tree(&mut random, &mut next_key, 4);
    let viewport = Size {
        width: 800.0,
        height: 600.0,
    };
    let mut memory = Kept::default();
    let narrow = EstimateMeasure {
        char_width: 8.0,
        line_height: 16.0,
    };
    let wide = EstimateMeasure {
        char_width: 14.0,
        line_height: 22.0,
    };
    same(&spec, viewport, narrow, 1, &mut memory, "first");
    same(
        &spec,
        viewport,
        wide,
        2,
        &mut memory,
        "the measure changed with its epoch",
    );
    same(&spec, viewport, narrow, 3, &mut memory, "and back");
}

#[test]
fn an_unchanged_frame_measures_nothing_and_a_changed_text_measures_only_its_own() {
    let measure = EstimateMeasure::default();
    let viewport = Size {
        width: 800.0,
        height: 600.0,
    };
    let page = |counter: &str| {
        Node::container("page").child(Node::text("counter", counter)).child(
            Node::container("rows").with_children((0..50).map(|index| Node::text(format!("row-{index}"), "a row"))),
        )
    };
    let mut memory = Kept::default();
    let scroll = BTreeMap::new();
    let first = memory.lay_out(page("frame 1"), viewport, measure, &scroll, 0);
    assert!(first.stats.measured_leaves >= 51, "the first frame measures everything");
    let same = memory.lay_out(page("frame 1"), viewport, measure, &scroll, 0);
    assert_eq!(same.stats.measured_leaves, 0);
    let changed = memory.lay_out(page("frame 2"), viewport, measure, &scroll, 0);
    assert!(
        changed.stats.measured_leaves <= 8,
        "measured {}",
        changed.stats.measured_leaves
    );
}

#[test]
fn a_frame_that_moves_nothing_keeps_the_placed_nodes_and_one_that_moves_a_node_places_its_subtree() {
    let tree = |title: &str, width: f32| {
        Node::container("root").with_children([
            Node::text("title", title),
            Node::container("panel")
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(width),
                        height: Dimension::Px(40.0),
                    },
                    ..LayoutStyle::default()
                })
                .child(Node::text("inside", "kept")),
            Node::text("after", "below the panel"),
        ])
    };
    let viewport = Size {
        width: 400.0,
        height: 300.0,
    };
    let measure = EstimateMeasure::default();
    let scroll = BTreeMap::new();
    let mut memory = Kept::default();
    let lay_out = |root: Node, memory: &mut Kept| memory.lay_out(root, viewport, measure, &scroll, 0);
    let first = lay_out(tree("frame 1", 100.0), &mut memory);
    let (nodes, paths) = (
        first.nodes().as_ptr(),
        first.nodes().iter().map(|node| Arc::as_ptr(&node.path)),
    );
    let paths: Vec<_> = paths.collect();
    drop(first);
    // Another text of the same size: solved again, but nothing moves.
    let second = lay_out(tree("frame 2", 100.0), &mut memory);
    assert!(second.stats.measured_leaves > 0);
    assert!(
        std::ptr::eq(second.nodes().as_ptr(), nodes),
        "the nodes are placed in the same vector"
    );
    drop(second);
    let third = lay_out(tree("frame 2", 160.0), &mut memory);
    assert!(std::ptr::eq(third.nodes().as_ptr(), nodes));
    assert_eq!(
        third.get(&NodeKey::new("panel")).map(|node| node.rect.width),
        Some(160.0)
    );
    let kept_paths: Vec<_> = third.nodes().iter().map(|node| Arc::as_ptr(&node.path)).collect();
    assert_eq!(kept_paths, paths, "a node that only moved keeps its path");
    // A layout someone still holds is not changed under them: the next frame places into a copy.
    let fourth = lay_out(tree("frame 2", 120.0), &mut memory);
    assert_eq!(
        third.get(&NodeKey::new("panel")).map(|node| node.rect.width),
        Some(160.0)
    );
    assert_eq!(
        fourth.get(&NodeKey::new("panel")).map(|node| node.rect.width),
        Some(120.0)
    );
}

/// An image whose size comes from somewhere the tree does not show, as a decoded picture's does.
struct Outside(std::cell::Cell<f32>);

impl zelazo_layout::Measure for Outside {
    fn measure(&self, _: &Node, _: Size<Option<f32>>, _: Size<zelazo_layout::Available>) -> Size<f32> {
        Size {
            width: self.0.get(),
            height: 10.0,
        }
    }
}

#[test]
fn a_leaf_that_is_not_text_is_measured_every_frame_even_in_an_unchanged_tree() {
    let tree = || Node::container("root").child(Node::image("picture", "asset"));
    let viewport = Size {
        width: 400.0,
        height: 300.0,
    };
    let measure = Outside(std::cell::Cell::new(30.0));
    let scroll = BTreeMap::new();
    let mut memory = LayoutMemory::default();
    let first = layout_window_remembering(&tree(), viewport, &measure, &scroll, 0, &TreeChanges::All, &mut memory);
    assert_eq!(
        first.get(&NodeKey::new("picture")).map(|node| node.rect.width),
        Some(30.0)
    );
    drop(first);
    measure.0.set(50.0);
    let second = layout_window_remembering(&tree(), viewport, &measure, &scroll, 0, &TreeChanges::None, &mut memory);
    assert_eq!(
        second.get(&NodeKey::new("picture")).map(|node| node.rect.width),
        Some(50.0)
    );
}

#[test]
fn a_text_that_takes_the_room_of_the_text_before_it_leaves_every_box_solved() {
    let measure = EstimateMeasure::default();
    let viewport = Size {
        width: 800.0,
        height: 600.0,
    };
    let page = |counter: &str| {
        Node::container("page")
            .child(Node::container("head").child(Node::text("counter", counter)))
            .child(
                Node::container("rows").with_children((0..50).map(|index| Node::text(format!("row-{index}"), "a row"))),
            )
    };
    let width = |layout: &Layout| layout.get(&NodeKey::new("counter")).map(|node| node.rect.width);
    let mut memory = Kept::default();
    let scroll = BTreeMap::new();
    let first = memory.lay_out(page("frame-1"), viewport, measure, &scroll, 0);
    assert_eq!(first.stats.solved, 54);
    // Only the root, whose box every solve writes.
    let still = memory.lay_out(page("frame-1"), viewport, measure, &scroll, 0);
    assert_eq!((still.stats.solved, still.stats.measured_leaves), (1, 0));

    let as_wide = memory.lay_out(page("frame-2"), viewport, measure, &scroll, 0);
    assert_eq!(as_wide.stats.solved, 1, "the same room: nothing is solved again");
    assert!(
        as_wide.stats.measured_leaves > 0,
        "the new text was asked what the old one was"
    );
    assert_eq!(width(&as_wide), width(&first));

    let wider = memory.lay_out(page("frame-10"), viewport, measure, &scroll, 0);
    assert!(
        wider.stats.solved > 1,
        "another room: the boxes around it are solved again"
    );
    assert_eq!(width(&wider), Some(64.0));

    let as_wide_again = memory.lay_out(page("frame-11"), viewport, measure, &scroll, 0);
    assert_eq!(
        as_wide_again.stats.solved, 1,
        "the answers kept are those of the wider text"
    );
    assert_eq!(width(&as_wide_again), Some(64.0));
}

#[test]
fn a_node_that_starts_or_stops_overhanging_changes_what_the_boxes_around_it_report() {
    let fixed = |width: f32, height: f32| LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    };
    let tree = |overhangs: bool| {
        let mut badge = Node::container("badge").layout(fixed(40.0, 16.0));
        badge.marks.set(NodeMark::Overhangs, overhangs);
        let icon = Node::container("icon").layout(fixed(24.0, 24.0)).child(badge);
        Node::container("root").child(Node::container("row").layout(fixed(30.0, 24.0)).child(icon))
    };
    let viewport = Size {
        width: 400.0,
        height: 300.0,
    };
    let measure = EstimateMeasure::default();
    let scroll = BTreeMap::new();
    let mut memory = Kept::default();
    for (overhangs, reported) in [(false, 2), (true, 0), (false, 2), (true, 0)] {
        let fresh = layout_window_scrolled(&tree(overhangs), viewport, &measure, &scroll);
        let kept = memory.lay_out(tree(overhangs), viewport, measure, &scroll, 0);
        equal(&fresh, &kept, "overhanging or not");
        assert_eq!(kept.diagnostics.len(), reported, "{:?}", kept.diagnostics);
    }
}
