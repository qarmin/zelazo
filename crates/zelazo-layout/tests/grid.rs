//! Grid layout: fixed, fractional and content-sized tracks, explicit placement with spans, auto-placement.

use zelazo_ir::{Display, Grid, GridPlace, LayoutStyle, Node, Size, Track};
use zelazo_layout::{EstimateMeasure, Layout, Rect, layout_window};

fn lay(root: &Node) -> Layout {
    layout_window(
        root,
        Size {
            width: 400.0,
            height: 300.0,
        },
        &EstimateMeasure::default(),
    )
}

fn rect(layout: &Layout, key: &str) -> Rect {
    layout.get(&key.into()).map_or_else(|| panic!("no {key}"), |n| n.rect)
}

fn grid(columns: Vec<Track>, rows: Vec<Track>) -> LayoutStyle {
    LayoutStyle {
        display: Display::Grid,
        gap: 10.0,
        grid: Grid {
            columns,
            rows,
            ..Grid::default()
        }
        .into(),
        ..LayoutStyle::default()
    }
}

fn cell(key: &str) -> Node {
    Node::container(key)
}

fn placed(key: &str, column: GridPlace, row: GridPlace) -> Node {
    Node::container(key).layout(LayoutStyle {
        grid: Grid {
            column,
            row,
            ..Grid::default()
        }
        .into(),
        ..LayoutStyle::default()
    })
}

#[test]
fn fixed_and_fractional_tracks_share_the_width_after_gaps() {
    let root = Node::container("root")
        .layout(grid(
            vec![Track::Px(100.0), Track::Fr(1.0), Track::Fr(3.0)],
            vec![Track::Px(50.0)],
        ))
        .with_children([cell("a"), cell("b"), cell("c")]);
    let layout = lay(&root);
    assert!(layout.diagnostics.is_empty(), "{:?}", layout.diagnostics);
    // 400 - 100 - 2 gaps of 10 leaves 280: one share of 70, three of 210.
    assert_eq!(rect(&layout, "a"), Rect::new(0.0, 0.0, 100.0, 50.0));
    assert_eq!(rect(&layout, "b"), Rect::new(110.0, 0.0, 70.0, 50.0));
    assert_eq!(rect(&layout, "c"), Rect::new(190.0, 0.0, 210.0, 50.0));
}

#[test]
fn placed_children_span_tracks_and_the_rest_flow_into_free_cells() {
    let root = Node::container("root")
        .layout({
            let mut style = grid(vec![Track::Fr(1.0); 3], vec![Track::Px(60.0)]);
            style.grid.auto_rows = vec![Track::Px(40.0)];
            style
        })
        .with_children([
            placed("header", GridPlace::spanning(1, 3), GridPlace::at(1)),
            placed("side", GridPlace::at(1), GridPlace::spanning(2, 2)),
            cell("first"),
            cell("second"),
            cell("third"),
        ]);
    let layout = lay(&root);
    assert!(layout.diagnostics.is_empty(), "{:?}", layout.diagnostics);
    let third = (400.0 - 20.0) / 3.0;
    assert_eq!(rect(&layout, "header").width, 400.0);
    assert_eq!(rect(&layout, "header").height, 60.0);
    let side = rect(&layout, "side");
    assert_eq!(
        (side.x, side.y, side.height),
        (0.0, 70.0, 90.0),
        "two auto rows of 40 and a gap"
    );
    let first = rect(&layout, "first");
    assert_eq!((first.y, first.height), (70.0, 40.0));
    assert!((first.x - (third + 10.0)).abs() <= 1.0, "{first:?}");
    let third_cell = rect(&layout, "third");
    assert_eq!(third_cell.y, 120.0, "the row after, next to the side");
    assert!((third_cell.x - first.x).abs() <= 0.5);
}

#[test]
fn a_grid_style_survives_json_and_bad_tracks_are_reported() {
    let mut style = grid(
        vec![Track::Px(80.0), Track::Fr(1.0), Track::MinContent],
        vec![Track::Auto],
    );
    style.grid.column = GridPlace::spanning(2, 2);
    let json = serde_json::to_string(&style).unwrap();
    assert!(json.contains("\"display\":\"grid\""), "{json}");
    assert!(json.contains("{\"fr\":1.0}"), "{json}");
    assert_eq!(serde_json::from_str::<LayoutStyle>(&json).unwrap(), style);
    assert!(!grid(vec![Track::Fr(f32::NAN)], vec![]).is_finite());
}
