//! How large a tree is by what it shows, apart from a window. The estimate makes every character 8 wide and 16 tall.

use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, MAX_DEPTH, Node, Overflow, Room, Size};
use zelazo_layout::{EstimateMeasure, content_size};

fn of(root: &Node, room: Room) -> (f32, f32) {
    content_size(root, room, &EstimateMeasure::default()).map_or((-1.0, -1.0), |size| (size.width, size.height))
}

fn boxed(key: &str, layout: LayoutStyle, children: impl IntoIterator<Item = Node>) -> Node {
    let mut node = Node::container(key);
    node.layout = layout;
    node.children = children.into_iter().collect();
    node
}

fn toolbar() -> Node {
    let row = LayoutStyle {
        gap: 10.0,
        padding: Edges::all(5.0),
        ..LayoutStyle::default()
    };
    boxed("bar", row, [Node::text("a", "aa bbbb"), Node::text("b", "cccccc")])
}

#[test]
fn a_row_is_as_wide_as_its_texts_unwrapped_or_as_their_longest_words() {
    assert_eq!(of(&toolbar(), Room::Unlimited), (7.0 * 8.0 + 48.0 + 20.0, 26.0));
    assert_eq!(of(&toolbar(), Room::Narrowest), (4.0 * 8.0 + 48.0 + 20.0, 42.0));
}

#[test]
fn a_width_says_how_tall_the_wrapped_text_is() {
    let text = Node::text("t", "aaa bbb ccc");
    assert_eq!(of(&text, Room::Width(64.0)).1, 32.0);
    assert_eq!(of(&text, Room::Width(500.0)).1, 16.0);
    assert_eq!(of(&text, Room::Width(0.0)).1, 48.0);
    assert!(of(&text, Room::Width(f32::NAN)).1.is_finite());
}

#[test]
fn margins_and_a_size_of_its_own_count() {
    let layout = LayoutStyle {
        size: Size {
            width: Dimension::Px(100.0),
            height: Dimension::Px(30.0),
        },
        margin: Edges::all(4.0),
        ..LayoutStyle::default()
    };
    let node = boxed("fixed", layout, []);
    for room in [Room::Narrowest, Room::Unlimited, Room::Width(400.0)] {
        assert_eq!(of(&node, room), (108.0, 38.0), "{room:?}");
    }
}

#[test]
fn what_scrolls_needs_no_room_along_that_axis() {
    for overflow in [Overflow::Scroll, Overflow::ScrollHidden] {
        let list = LayoutStyle {
            direction: FlexDirection::Column,
            overflow_y: overflow,
            ..LayoutStyle::default()
        };
        let pane = |list: LayoutStyle| {
            let rows = (0..50).map(|row| Node::text(format!("row-{row}"), "a row"));
            let column = LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            };
            boxed(
                "pane",
                column,
                [Node::text("title", "Files"), boxed("list", list, rows)],
            )
        };
        assert_eq!(of(&pane(list.clone()), Room::Width(200.0)).1, 16.0);
        assert_eq!(of(&pane(list.clone()), Room::Narrowest), (40.0, 16.0));
        assert_eq!(of(&pane(list.clone()), Room::Unlimited), (40.0, 51.0 * 16.0));
        let mut least = list;
        least.min_size.height = Dimension::Px(48.0);
        assert_eq!(of(&pane(least), Room::Width(200.0)).1, 64.0, "its least size counts");
    }
    let band = LayoutStyle {
        overflow_x: Overflow::Scroll,
        ..LayoutStyle::default()
    };
    let band = boxed("band", band, [Node::text("line", "abcdefghij")]);
    assert_eq!(of(&band, Room::Narrowest).0, 0.0);
    assert_eq!(of(&band, Room::Unlimited).0, 80.0);
}

#[test]
fn a_part_of_the_place_with_a_least_size_counts_with_that() {
    let mut layout = LayoutStyle::default();
    layout.size.width = Dimension::Percent(100.0);
    let node = |layout: &LayoutStyle| boxed("filling", layout.clone(), [Node::text("line", "abcdefghij")]);
    assert_eq!(of(&node(&layout), Room::Narrowest).0, 80.0, "no least width said");
    layout.min_size.width = Dimension::Px(30.0);
    assert_eq!(of(&node(&layout), Room::Narrowest).0, 30.0);
    assert_eq!(of(&node(&layout), Room::Unlimited).0, 80.0);
}

#[test]
fn odd_trees_have_a_size_or_none() {
    let odd = LayoutStyle {
        size: Size {
            width: Dimension::Px(f32::NAN),
            height: Dimension::Auto,
        },
        margin: Edges::all(f32::INFINITY),
        ..LayoutStyle::default()
    };
    let node = boxed("odd", odd, [Node::text("t", "abc")]);
    assert_eq!(of(&node, Room::Unlimited), (24.0, 16.0));
    let mut deep = Node::container("leaf");
    for level in 0..=MAX_DEPTH {
        deep = boxed(&format!("level-{level}"), LayoutStyle::default(), [deep]);
    }
    assert!(content_size(&deep, Room::Unlimited, &EstimateMeasure::default()).is_none());
}
