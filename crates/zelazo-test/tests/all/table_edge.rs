//! A header or the edge of a column dragged to the edge of a table with more columns than fit scrolls it on.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_layout::ScrollBarLook;
use zelazo_test::{DesignLint, DesignRules, Harness};
use zelazo_widgets::{TableColumn, TableInput, TableState, table};

const COLUMNS: usize = 6;
const WIDTH: f32 = 100.0;
const VIEW: f32 = 300.0;

struct Files {
    table: TableState,
    direction: WritingDirection,
    reorderable: bool,
}

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        self.table.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        cx.directed(self.direction, |cx| {
            table(cx, "files", "Files", &self.table.columns, 50, 200.0)
                .order(&self.table.order)
                .reorderable(self.reorderable)
                .build(|row, column| format!("{row}:{column}"), |input| input)
        })
    }
}

fn harness(direction: WritingDirection) -> Harness<Files> {
    opened(direction, true)
}

fn opened(direction: WritingDirection, reorderable: bool) -> Harness<Files> {
    let columns = (0..COLUMNS).map(|i| TableColumn::new(format!("c{i}"), format!("C{i}"), WIDTH));
    let files = Files {
        table: TableState::new(columns.collect::<Vec<_>>()),
        direction,
        reorderable,
    };
    Harness::new(files).size(VIEW as u32, 260)
}

fn middle(h: &mut Harness<Files>, key: &str) -> (f32, f32) {
    let center = h.rect(key).expect("a node").center();
    (center.x, center.y)
}

fn scrolled(h: &mut Harness<Files>) -> f64 {
    let last = h.rect("files-content").expect("the content");
    f64::from(-last.x)
}

#[test]
fn a_header_held_at_the_edge_goes_to_the_last_place_and_back() {
    for (direction, far) in [(WritingDirection::Ltr, VIEW - 5.0), (WritingDirection::Rtl, 5.0)] {
        let mut h = harness(direction);
        let (x, y) = middle(&mut h, "files-head-c0");
        h.press_down((x, y)).unwrap();
        h.drag_to(far, y).unwrap();
        h.advance(2500);
        assert_eq!(h.app().table.order.last(), Some(&0), "{direction:?}");
        let head = h.rect("files-head-c0").unwrap();
        assert!(
            head.x >= -1.0 && head.x + head.width <= VIEW + 1.0,
            "{direction:?} {head:?}"
        );
        h.drag_to(VIEW - far, y).unwrap();
        h.advance(2500);
        assert_eq!(h.app().table.order.first(), Some(&0), "{direction:?}");
        h.release((VIEW - far, y)).unwrap();
        h.assert_clean();
    }
}

#[test]
fn the_edge_of_a_column_held_there_goes_on_with_the_pointer() {
    for (direction, way) in [(WritingDirection::Ltr, 1.0), (WritingDirection::Rtl, -1.0)] {
        let mut h = harness(direction);
        let (x, y) = middle(&mut h, "files-resize-c1");
        let far = if way > 0.0 { VIEW - 5.0 } else { 5.0 };
        h.press_down((x, y)).unwrap();
        h.drag_to(far, y).unwrap();
        h.advance(1000);
        let width = h.app().table.columns[1].width;
        assert!(width > 300.0, "{direction:?} {width}");
        let (grip, _) = middle(&mut h, "files-resize-c1");
        assert!((grip - far).abs() <= 4.0, "{direction:?} the edge is at {grip}");
        let held = h.app().table.columns[1].width;
        h.drag_to(VIEW / 2.0, y).unwrap();
        h.advance(1000);
        let width = h.app().table.columns[1].width;
        assert!(
            (held - width - (VIEW / 2.0 - 5.0)).abs() <= 4.0,
            "{direction:?} {held} {width}"
        );
        h.release((VIEW / 2.0, y)).unwrap();
        h.assert_clean();
    }
}

#[test]
fn a_drag_away_from_an_edge_it_began_at_scrolls_nothing() {
    let mut h = harness(WritingDirection::Ltr);
    h.drag("files-resize-c2", (VIEW - 10.0, 10.0)).unwrap();
    let before = scrolled(&mut h);
    let (x, y) = middle(&mut h, "files-resize-c2");
    assert!(x > VIEW - 24.0);
    h.press_down((x, y)).unwrap();
    h.drag_to(x - 3.0, y).unwrap();
    h.advance(1000);
    assert_eq!(scrolled(&mut h), before);
}

#[test]
fn a_header_held_below_the_table_does_not_scroll_its_rows() {
    let mut h = harness(WritingDirection::Ltr);
    let (x, y) = middle(&mut h, "files-head-c0");
    h.press_down((x, y)).unwrap();
    h.drag_to(x + 5.0, 255.0).unwrap();
    h.advance(1000);
    assert_eq!(h.rect("files-content").unwrap().y, h.rect("files-rows").unwrap().y);
    h.rect("files-row-0").unwrap();
    h.assert_clean();
}

#[test]
fn a_header_scrolled_away_with_its_rows_can_be_scrolled_back_so_the_lints_say_nothing() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        // A header the user drags about is left alone anyway.
        let mut h = opened(direction, false);
        for by in [0.0, 150.0, 1000.0] {
            let by = if direction == WritingDirection::Rtl { -by } else { by };
            h.scroll("files-body", by, 0.0).unwrap();
            let mut found = h.design_lints(&DesignRules::desktop().with_advice()).unwrap();
            found.retain(|lint| !matches!(lint, DesignLint::NestedScroll { .. }));
            assert_eq!(found, [], "{direction:?} {by}");
        }
    }
}

#[test]
fn the_last_row_ends_above_the_scroll_bar_under_the_rows() {
    let mut h = harness(WritingDirection::Ltr);
    let bar = ScrollBarLook::default();
    let room = bar.thickness + 2.0 * bar.margin;
    let (row, below) = {
        h.scroll("files-body", 0.0, 1.0e6).unwrap();
        let table = h.rect("files-body").unwrap();
        (h.rect("files-row-49").unwrap(), table.bottom())
    };
    assert_eq!(below - row.bottom(), room);

    let wide = TableColumn::new("only", "Only", WIDTH);
    let mut h = Harness::new(Files {
        table: TableState::new(vec![wide]),
        direction: WritingDirection::Ltr,
        reorderable: false,
    })
    .size(VIEW as u32, 260);
    h.scroll("files-body", 0.0, 1.0e6).unwrap();
    let table = h.rect("files-body").unwrap();
    assert_eq!(
        h.rect("files-row-49").unwrap().bottom(),
        table.bottom(),
        "no bar, no room for it"
    );
}
