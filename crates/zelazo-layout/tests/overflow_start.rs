//! Content that sticks out of the left or top edge of its box is reported as what sticks out of the other two is.

use std::collections::BTreeMap;

use zelazo_ir::{
    Align, Code, DataValue, Dimension, Edges, Justify, LayoutStyle, Node, Overflow, Position, Size, TreeChanges,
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
        ..LayoutStyle::default()
    };
    edit(&mut style);
    Node::container(key).layout(style)
}

/// A row 100 wide with three boxes of `width`.
fn row_of_three(width: f32, edit: impl FnOnce(&mut LayoutStyle)) -> Node {
    let boxes = ["a", "b", "c"].map(|key| sized(key, width, 20.0, |_| {}));
    Node::container("root").child(sized("row", 100.0, 20.0, edit).with_children(boxes))
}

fn reported(laid: &Layout) -> Vec<(String, BTreeMap<String, DataValue>)> {
    laid.diagnostics
        .iter()
        .filter(|found| found.code == Code::ContentOverflows)
        .map(|found| {
            let data = found.data.iter().map(|(name, value)| (name.clone(), value.clone()));
            (found.node.as_ref().map_or_default(ToString::to_string), data.collect())
        })
        .collect()
}

fn laid_out(root: &Node) -> Vec<(String, BTreeMap<String, DataValue>)> {
    reported(&layout_window(root, WINDOW, &EstimateMeasure::default()))
}

#[test]
fn a_row_justified_to_its_end_reports_what_starts_before_it() {
    let found = laid_out(&row_of_three(50.0, |style| style.justify = Justify::End));
    let [(path, data)] = found.as_slice() else {
        panic!("one report for the row: {found:?}");
    };
    assert_eq!(path, "root/row");
    assert_eq!(data.get("furthest_out"), Some(&DataValue::Text("a".to_owned())));
    assert_eq!(data.get("overflow_left"), Some(&DataValue::Float(50.0)));
    assert_eq!(laid_out(&row_of_three(30.0, |style| style.justify = Justify::End)), []);
}

#[test]
fn centered_content_too_high_for_its_box_is_reported_once() {
    let root = sized("root", 100.0, 100.0, |style| style.align_items = Align::Center).child(sized(
        "high",
        20.0,
        300.0,
        |_| {},
    ));
    assert_eq!(laid_out(&root).len(), 1);
}

#[test]
fn a_box_that_clips_and_a_child_placed_outside_on_purpose_are_not_reported() {
    let clipping = row_of_three(50.0, |style| {
        style.justify = Justify::End;
        style.overflow_x = Overflow::Clip;
    });
    assert_eq!(laid_out(&clipping), []);
    let placed = |edit: fn(&mut LayoutStyle)| {
        Node::container("root").child(sized("box", 100.0, 100.0, |_| {}).child(sized("mark", 10.0, 10.0, edit)))
    };
    let badge = placed(|style| {
        style.position = Position::Absolute;
        style.inset.left = Some(-5.0);
        style.inset.top = Some(-5.0);
    });
    assert_eq!(laid_out(&badge), []);
    let pulled = placed(|style| {
        style.margin = Edges {
            left: -5.0,
            ..Edges::default()
        }
    });
    assert_eq!(laid_out(&pulled), []);
    let hung = placed(|style| {
        style.position = Position::Absolute;
        style.inset.right = Some(95.0);
        style.inset.top = Some(0.0);
    });
    assert_eq!(
        laid_out(&hung).len(),
        1,
        "it asked for a distance from the other edge, and is too wide for it"
    );
}

#[test]
fn the_report_comes_and_goes_with_the_frames() {
    let measure = EstimateMeasure::default();
    let mut memory = LayoutMemory::default();
    let mut frame = |root: &Node| {
        let laid = layout_window_remembering(
            root,
            WINDOW,
            &measure,
            &BTreeMap::new(),
            0,
            &TreeChanges::All,
            &mut memory,
        );
        reported(&laid).len()
    };
    let end = |style: &mut LayoutStyle| style.justify = Justify::End;
    let clipped = |style: &mut LayoutStyle| {
        style.justify = Justify::End;
        style.overflow_x = Overflow::Clip;
    };
    assert_eq!(frame(&row_of_three(30.0, end)), 0);
    assert_eq!(frame(&row_of_three(50.0, end)), 1);
    assert_eq!(frame(&row_of_three(50.0, end)), 1, "nothing changed");
    assert_eq!(
        frame(&row_of_three(50.0, clipped)),
        0,
        "the row clips now, no child was placed again"
    );
    assert_eq!(frame(&row_of_three(50.0, end)), 1);
    assert_eq!(frame(&row_of_three(30.0, end)), 0);
}
