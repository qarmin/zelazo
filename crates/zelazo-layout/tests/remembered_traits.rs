use std::collections::BTreeMap;

use zelazo_ir::{Code, DataValue, Dimension, LayoutStyle, Node, Overflow, Size, Style, TreeChanges};
use zelazo_layout::{EstimateMeasure, Layout, LayoutMemory, layout_window, layout_window_remembering};

const WINDOW: Size<f32> = Size {
    width: 800.0,
    height: 600.0,
};

fn sized(key: &str, width: f32, height: f32) -> Node {
    Node::container(key).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

fn named_by_outer(laid: &Layout) -> Vec<DataValue> {
    let reported = laid.diagnostics.iter().filter(|d| d.code == Code::ContentOverflows);
    reported
        .filter(|d| d.node.as_ref().is_some_and(|at| at.to_string() == "root/outer"))
        .filter_map(|d| d.data.get("furthest_out").cloned())
        .collect()
}

/// `inner` clips on even frames and not on odd ones, `deep` gets a transform on frames 1 and 2.
fn tree(frame: usize) -> Node {
    let mut inner = sized("inner", 100.0, 80.0);
    if frame.is_multiple_of(2) {
        inner.layout.overflow_y = Overflow::Clip;
    }
    let mut deep = sized("deep", 50.0, 400.0);
    if (1..=2).contains(&frame) {
        deep = deep.style(Style::default().translate(4.0, 0.0));
    }
    let outer = sized("outer", 100.0, 100.0)
        .child(sized("tall", 100.0, 120.0))
        .child(inner.child(deep));
    Node::container("root").child(outer)
}

#[test]
fn what_a_frame_keeps_of_unchanged_nodes_follows_the_ones_that_changed() {
    let measure = EstimateMeasure::default();
    let mut memory = LayoutMemory::default();
    let mut last: Option<Node> = None;
    for frame in 0..6 {
        let root = tree(frame);
        let changes = last
            .as_ref()
            .map_or(TreeChanges::All, |last| TreeChanges::between(last, &root));
        let kept = layout_window_remembering(&root, WINDOW, &measure, &BTreeMap::new(), 0, &changes, &mut memory);
        let fresh = layout_window(&root, WINDOW, &measure);
        let culprit = if frame.is_multiple_of(2) { "inner" } else { "deep" };
        assert_eq!(
            named_by_outer(&kept),
            [DataValue::Text(culprit.to_owned())],
            "frame {frame}"
        );
        assert_eq!(kept.diagnostics, fresh.diagnostics, "frame {frame}");
        assert_eq!(memory.moves_any(), (1..=2).contains(&frame), "frame {frame}");
        last = Some(root);
    }
}
