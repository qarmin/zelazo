use super::*;

fn built(count: usize, scroll_y: f64) -> zelazo_app::Built<u8> {
    let cx = ViewCx::default();
    virtual_list(&cx, "log", "Log", count, 20.0)
        .height(100.0)
        .scroll_to(1, scroll_y)
        .overscan(1)
        .build(|i| Element::text(format!("cell{i}"), format!("Row {i}")))
        .build()
}

#[test]
fn only_the_visible_rows_and_the_overscan_become_nodes() {
    let built = built(1_000_000, 0.0);
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let content = built.node.children.first().map(|c| c.children[0].children.len());
    assert_eq!(content, Some(6));
}

#[test]
fn rows_of_different_heights_stand_at_their_summed_tops() {
    let cx = ViewCx::default();
    let heights = RowHeights::new([28.0, 64.0, 28.0, 64.0]);
    let built = virtual_list(&cx, "tags", "Tags", 0, 28.0)
        .row_heights(&heights)
        .height(100.0)
        .overscan(0)
        .build(|i| Element::<u8>::text(format!("cell{i}"), format!("Row {i}")))
        .build();
    let rows = &built.node.children[0].children[0].children;
    let tops: Vec<_> = rows
        .iter()
        .map(|row| (row.layout.inset.top, row.layout.size.height))
        .collect();
    assert_eq!(
        tops,
        [
            (Some(0.0), Dimension::Px(28.0)),
            (Some(28.0), Dimension::Px(64.0)),
            (Some(92.0), Dimension::Px(28.0)),
        ]
    );
}

#[test]
fn a_requested_scroll_builds_the_rows_around_it_under_stable_keys() {
    let built = built(1_000_000, 20_000.0);
    let keys: Vec<&str> = built.node.children[0].children[0]
        .children
        .iter()
        .map(|r| r.key.as_str())
        .collect();
    assert_eq!(keys.first(), Some(&"log-row-999"));
    assert_eq!(
        built.scroll_requests.get(&zelazo_ir::NodeKey::new("log")),
        Some(&zelazo_app::ScrollRequest {
            request: 1,
            x: None,
            y: 20_000.0
        })
    );
}
