//! The row of a table or a tree under the pointer shows the theme's hover and pressed colors.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{TableColumn, TreeRow, button, column, table, tree_view};

struct Lists;

impl App for Lists {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let columns = [TableColumn::new("name", "Name", 120.0)];
        let rows = ["a", "b", "c"].map(|id| TreeRow {
            id: id.to_owned(),
            label: id.to_owned(),
            depth: 0,
            has_children: false,
            expanded: false,
        });
        column(
            cx,
            "page",
            Space::Md,
            [
                table(cx, "table", "Table", &columns, 3, 120.0).build(|row, _| format!("row {row}"), |_| ()),
                tree_view(cx, "tree", "Tree", &rows).height(80.0).build(|_| ()),
                button(cx, "other", "Other").on_press(()),
            ],
        )
    }
}

/// The color at the right end of a row, away from its text.
fn fill(h: &mut Harness<Lists>, row: &str) -> [u8; 4] {
    let rect = h.rect(row).expect("the row");
    let frame = h.frame().expect("a frame");
    frame
        .pixel((rect.x + rect.width - 4.0) as u32, (rect.y + rect.height / 2.0) as u32)
        .expect("a pixel in the window")
}

fn middle(h: &mut Harness<Lists>, row: &str) -> Selector {
    let rect = h.rect(row).expect("the row");
    Selector::Point(rect.x + rect.width - 4.0, rect.y + rect.height / 2.0)
}

#[test]
fn the_row_under_the_pointer_is_hovered_and_pressed() {
    for (list, rows) in [
        ("table", ["table-row-0", "table-row-1"]),
        ("tree", ["tree-row-0", "tree-row-1"]),
    ] {
        let mut h = Harness::new(Lists).size(400, 400);
        let rest = fill(&mut h, rows[1]);
        assert_eq!(rest, fill(&mut h, rows[0]), "{list}");
        let at = middle(&mut h, rows[1]);
        h.hover(at.clone()).unwrap();
        let hovered = fill(&mut h, rows[1]);
        assert_ne!(hovered, rest, "{list}: the row under the pointer");
        assert_eq!(fill(&mut h, rows[0]), rest, "{list}: the other rows stay");
        h.press_down(at).unwrap();
        let pressed = fill(&mut h, rows[1]);
        assert_ne!(pressed, hovered, "{list}: pressed differs from hovered");
        h.pointer_leave();
        assert_eq!(
            fill(&mut h, rows[1]),
            rest,
            "{list}: back at rest once the pointer leaves"
        );
        h.assert_clean();
    }
}

#[test]
fn only_the_lists_ask_where_the_pointer_is_over_them() {
    let mut h = Harness::new(Lists).size(400, 400);
    h.frame().unwrap();
    assert!(h.runtime().view_reads_pointer_over(&NodeKey::new("table")));
    assert!(h.runtime().view_reads_pointer_over(&NodeKey::new("tree")));
    assert!(!h.runtime().view_reads_pointer_over(&NodeKey::new("other")));
}
