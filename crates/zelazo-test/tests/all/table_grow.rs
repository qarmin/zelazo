//! Columns that share the width a table has left.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::WritingDirection::{self, Ltr, Rtl};
use zelazo_test::{DesignLint, DesignRules, Harness};
use zelazo_widgets::{TableColumn, TableInput, TableState, label, table};

const KEYS: [&str; 4] = ["name", "size", "path", "kind"];
/// The frame around a table 600 px wide leaves this to its columns.
const INNER: f32 = 598.0;

struct Files {
    table: TableState,
    direction: WritingDirection,
    whole_rows: bool,
}

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        self.table.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        cx.directed(self.direction, |cx| {
            let files = table(cx, "files", "Files", &self.table.columns, 100, 200.0)
                .order(&self.table.order)
                .reorderable(true);
            if self.whole_rows {
                let widths = files.shown_widths();
                return files.build_rows(
                    |row| label(&format!("whole-{row}"), format!("{widths:?}")),
                    |input| input,
                );
            }
            files.build(|row, column| format!("{row}:{column}"), |input| input)
        })
    }
}

/// `name` and `path` grow by these parts from 100 px, `size` and `kind` stay 80 px wide.
fn files(direction: WritingDirection, name: f32, path: f32) -> Files {
    Files {
        table: TableState::new(vec![
            TableColumn::new("name", "Name", 100.0).grows(name),
            TableColumn::new("size", "Size", 80.0),
            TableColumn::new("path", "Path", 100.0).grows(path),
            TableColumn::new("kind", "Kind", 80.0),
        ]),
        direction,
        whole_rows: false,
    }
}

fn opened(files: Files) -> Harness<Files> {
    let mut h = Harness::new(files).size(600, 260);
    h.settle();
    h
}

fn harness(direction: WritingDirection, name: f32, path: f32) -> Harness<Files> {
    opened(files(direction, name, path))
}

/// The widths of the headers, each compared with a cell below it.
fn shown(h: &mut Harness<Files>) -> Vec<f32> {
    KEYS.iter()
        .filter_map(|key| {
            let head = h.rect(format!("files-head-{key}").as_str()).ok()?;
            let cell = h.rect(format!("files-cell-2-{key}").as_str()).expect("a cell");
            assert_eq!((head.x, head.width), (cell.x, cell.width), "{key}");
            Some(head.width)
        })
        .collect()
}

fn drag_edge(h: &mut Harness<Files>, column: &str, by: f32) {
    let edge = h
        .rect(format!("files-resize-{column}").as_str())
        .expect("an edge")
        .center();
    h.drag((edge.x, edge.y), (edge.x + by, edge.y)).expect("a drag");
}

#[test]
fn growing_columns_fill_the_table_by_their_parts_and_follow_its_width() {
    for direction in [Ltr, Rtl] {
        let mut h = harness(direction, 1.0, 2.0);
        let rest = INNER - 360.0;
        assert_eq!(
            shown(&mut h),
            [100.0 + (rest / 3.0).floor(), 80.0, 100.0 + (rest / 1.5).floor(), 80.0]
        );
        h.resize(300, 260);
        h.settle();
        assert_eq!(shown(&mut h), [100.0, 80.0, 100.0, 80.0], "never below their own");
        h.resize(900, 260);
        h.settle();
        let filled: f32 = shown(&mut h).iter().sum();
        assert!((896.0..=898.0).contains(&filled), "{filled}");
        h.assert_clean();
    }
}

#[test]
fn a_hidden_column_leaves_its_width_to_those_that_grow() {
    let mut h = harness(Ltr, 1.0, 0.0);
    assert_eq!(shown(&mut h), [INNER - 260.0, 80.0, 100.0, 80.0]);
    let mut hidden = files(Ltr, 1.0, 0.0);
    hidden.table.show(2, false);
    let mut h = opened(hidden);
    assert_eq!(shown(&mut h), [INNER - 160.0, 80.0, 80.0]);
}

#[test]
fn a_dragged_edge_stays_under_the_pointer_and_the_columns_after_it_take_the_rest() {
    for (direction, outwards) in [(Ltr, 1.0), (Rtl, -1.0)] {
        for by in [40.0, -30.0] {
            let mut h = harness(direction, 1.0, 1.0);
            let before = shown(&mut h);
            let edge = h.rect("files-resize-size").expect("an edge").center().x;
            drag_edge(&mut h, "size", by * outwards);
            h.settle();
            let after = shown(&mut h);
            assert_eq!(
                after,
                [before[0], before[1] + by, before[2] - by, before[3]],
                "{direction:?} by {by}"
            );
            assert_eq!(
                h.rect("files-resize-size").expect("an edge").center().x,
                edge + by * outwards
            );
            h.resize(700, 260);
            h.settle();
            let wider = shown(&mut h);
            assert_eq!(wider, [after[0], after[1], after[2] + 100.0, after[3]]);
        }
    }
}

#[test]
fn a_growing_column_dragged_narrower_begins_from_what_was_shown() {
    let mut h = harness(Ltr, 1.0, 0.0);
    drag_edge(&mut h, "name", -50.0);
    assert_eq!(shown(&mut h), [INNER - 310.0, 80.0, 100.0, 80.0]);
    drag_edge(&mut h, "name", -5.0);
    assert_eq!(shown(&mut h), [INNER - 315.0, 80.0, 100.0, 80.0]);
}

#[test]
fn escape_puts_the_edge_of_a_growing_column_back() {
    let mut h = harness(Ltr, 1.0, 1.0);
    let before = shown(&mut h);
    let edge = h.rect("files-resize-name").expect("an edge").center();
    h.press_at((edge.x, edge.y), zelazo_app::Modifiers::NONE, 1).unwrap();
    h.drag_to(edge.x + 60.0, edge.y).unwrap();
    assert_ne!(shown(&mut h), before);
    h.key(zelazo_app::Key::Escape).unwrap();
    h.settle();
    assert_eq!(shown(&mut h), before);
}

#[test]
fn rows_of_the_application_get_the_widths() {
    let mut h = opened(Files {
        whole_rows: true,
        ..files(Ltr, 1.0, 0.0)
    });
    h.assert_clean();
    assert_eq!(h.text("whole-1").as_deref(), Some("[338.0, 80.0, 100.0, 80.0]"));
    h.double_click("files-resize-name").unwrap();
    assert_eq!(h.app().table.columns[0].grow, 1.0, "nothing to fit, nothing changes");
}

#[test]
fn parts_that_are_no_number_or_less_than_nothing_do_not_grow() {
    for parts in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        let mut h = harness(Ltr, parts, 1.0);
        assert_eq!(shown(&mut h), [100.0, 80.0, INNER - 260.0, 80.0], "{parts}");
    }
}

#[test]
fn parts_too_small_or_too_large_for_a_number_still_share_what_is_left() {
    let rest = INNER - 360.0;
    for parts in [1e-44, 3e38] {
        let mut h = harness(Ltr, parts, 0.0);
        assert_eq!(shown(&mut h), [100.0 + rest, 80.0, 100.0, 80.0], "{parts}");
        let mut h = harness(Ltr, parts, parts);
        let half = 100.0 + (rest / 2.0).floor();
        assert_eq!(shown(&mut h), [half, 80.0, half, 80.0], "{parts}");
        h.assert_clean();
    }
}

#[test]
fn a_title_too_long_for_its_column_ends_in_an_ellipsis_on_one_line() {
    let long = Files {
        table: TableState::new(vec![
            TableColumn::new("name", "Name", 100.0),
            TableColumn::new("modified", "Modified (UTC)", 60.0),
        ]),
        direction: Ltr,
        whole_rows: false,
    };
    let mut h = opened(long);
    let (short, title) = (
        h.rect("files-title-name").unwrap(),
        h.rect("files-title-modified").unwrap(),
    );
    assert_eq!((title.y, title.height), (short.y, short.height));
    let lints = h.design_lints(&DesignRules::desktop().with_advice()).unwrap();
    assert!(
        matches!(lints.as_slice(), [DesignLint::ShortenedText { key, .. }] if key == "files-title-modified"),
        "{lints:?}"
    );
}
