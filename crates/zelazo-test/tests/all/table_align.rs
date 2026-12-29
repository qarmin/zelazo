//! A column of numbers whose title and cells stand at the far edge.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::Harness;
use zelazo_widgets::{SortOrder, TableColumn, TableInput, table};

struct Sizes {
    columns: Vec<TableColumn>,
    sorted: bool,
    direction: WritingDirection,
}

impl App for Sizes {
    type Msg = TableInput;

    fn update(&mut self, _: TableInput) -> Task<TableInput> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        cx.directed(self.direction, |cx| {
            Element::container("root").child(
                table(cx, "files", "Files", &self.columns, 3, 150.0)
                    .sorted(self.sorted.then_some((1, SortOrder::Descending)))
                    .build(|row, _| "1".repeat(row + 1), |input| input),
            )
        })
    }
}

fn harness(sorted: bool, direction: WritingDirection) -> Harness<Sizes> {
    let columns = vec![
        TableColumn::new("name", "Name", 100.0),
        TableColumn::new("size", "Size", 120.0).at_end(),
    ];
    Harness::new(Sizes {
        columns,
        sorted,
        direction,
    })
    .size(300, 160)
}

/// The left and right edges of the title and of the cells of the column of sizes.
fn edges(ui: &mut Harness<Sizes>) -> Vec<(f32, f32)> {
    ui.assert_clean();
    let tree = ui.tree().expect("a tree");
    let edge = |key: &str| {
        let rect = tree.nodes.iter().find(|node| node.key.as_str() == key).expect(key).rect;
        (rect.x, rect.x + rect.width)
    };
    [
        "files-title-size",
        "files-cell-0-size-text",
        "files-cell-1-size-text",
        "files-cell-2-size-text",
    ]
    .map(edge)
    .to_vec()
}

#[test]
fn the_title_and_the_cells_of_a_column_at_the_end_share_the_right_edge_sorted_or_not() {
    for sorted in [false, true] {
        let edges = edges(&mut harness(sorted, WritingDirection::Ltr));
        assert!(edges.iter().all(|edge| (edge.1 - edges[0].1).abs() <= 1.0), "{edges:?}");
        assert!(edges[3].0 < edges[1].0 && edges[0].1 > 190.0, "{edges:?}");
    }
}

#[test]
fn from_right_to_left_the_far_edge_is_the_left_one() {
    let edges = edges(&mut harness(true, WritingDirection::Rtl));
    assert!(edges.iter().all(|edge| (edge.0 - edges[0].0).abs() <= 1.0), "{edges:?}");
}
