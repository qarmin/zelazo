use std::collections::BTreeMap;

use zelazo_ir::{FlexDirection, Node, NodeKey, Overflow, Size};
use zelazo_layout::{EstimateMeasure, Layout, layout_window_scrolled};

use crate::*;

fn scrolled(offset: (f64, f64)) -> Layout {
    let list = Node::container("list").layout(with(|s| {
        s.direction = FlexDirection::Column;
        s.size = px(100.0, 100.0);
        s.overflow_y = Overflow::Scroll;
    }));
    let root =
        Node::container("root").child(list.with_children((0..3).map(|i| sized(&format!("row{i}"), 100.0, 100.0))));
    let offsets = BTreeMap::from([(NodeKey::new("list"), offset)]);
    layout_window_scrolled(
        &root,
        Size {
            width: 400.0,
            height: 400.0,
        },
        &EstimateMeasure::default(),
        &offsets,
    )
}

#[test]
fn scrolling_moves_the_content_but_not_the_container_or_its_clip() {
    let layout = scrolled((0.0, 150.0));
    let y = |key: &str| layout.get(&NodeKey::new(key)).unwrap().rect.y;
    assert_eq!((y("row0"), y("row1"), y("row2")), (-150.0, -50.0, 50.0));
    let list = layout.get(&NodeKey::new("list")).unwrap();
    assert_eq!(list.rect.y, 0.0);
    let row = layout.get(&NodeKey::new("row1")).unwrap();
    let clip = row.clip.unwrap();
    assert_eq!((clip.y, clip.height), (0.0, 100.0));
}

#[test]
fn a_scroll_offset_is_clamped_to_the_scrollable_range() {
    let layout = scrolled((0.0, 5000.0));
    assert_eq!(layout.get(&NodeKey::new("row0")).unwrap().rect.y, -200.0);
    let negative = scrolled((-30.0, -30.0));
    assert_eq!(negative.get(&NodeKey::new("row0")).unwrap().rect.y, 0.0);
}

#[test]
fn a_scroll_offset_that_is_not_a_number_is_ignored() {
    let layout = scrolled((f64::NAN, f64::INFINITY));
    assert_eq!(layout.get(&NodeKey::new("row0")).unwrap().rect.y, 0.0);
}

#[test]
fn offsets_of_nested_scroll_containers_add_up() {
    let inner = Node::container("inner").layout(with(|s| {
        s.direction = FlexDirection::Column;
        s.size = px(100.0, 100.0);
        s.overflow_y = Overflow::Scroll;
        s.shrink = 0.0;
    }));
    let outer = Node::container("outer").layout(with(|s| {
        s.direction = FlexDirection::Column;
        s.size = px(100.0, 100.0);
        s.overflow_y = Overflow::Scroll;
    }));
    let root = Node::container("root").child(
        outer
            .child(sized("spacer", 100.0, 100.0))
            .child(inner.with_children((0..3).map(|i| sized(&format!("cell{i}"), 100.0, 100.0)))),
    );
    let offsets = BTreeMap::from([
        (NodeKey::new("outer"), (0.0, 40.0)),
        (NodeKey::new("inner"), (0.0, 100.0)),
    ]);
    let layout = layout_window_scrolled(
        &root,
        Size {
            width: 400.0,
            height: 400.0,
        },
        &EstimateMeasure::default(),
        &offsets,
    );
    assert_eq!(layout.get(&NodeKey::new("inner")).unwrap().rect.y, 60.0);
    assert_eq!(layout.get(&NodeKey::new("cell0")).unwrap().rect.y, -40.0);
}
