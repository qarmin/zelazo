//! A table where the text runs from the right: its first column is at the right, and the header, the grips and the
//! presses follow it.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::WritingDirection::{self, Ltr, Rtl};
use zelazo_test::Harness;
use zelazo_widgets::{SortOrder, TableColumn, TableInput, TableState, table};

struct Files {
    table: TableState,
    direction: WritingDirection,
}

#[derive(Clone, Debug)]
enum Msg {
    Table(TableInput),
    Direction(WritingDirection),
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Table(input) => drop(self.table.apply(input)),
            Msg::Direction(direction) => self.direction = direction,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| {
            table(cx, "files", "Files", &self.table.columns, 100, 200.0)
                .selected(self.table.selected)
                .sorted(self.table.sort)
                .order(&self.table.order)
                .reorderable(true)
                .reveal_selected(self.table.reveal)
                .build(|row, column| format!("{row}-{column}"), Msg::Table)
        })
    }
}

fn files(widths: [f32; 3], direction: WritingDirection) -> Harness<Files> {
    let [name, size, kind] = widths;
    let columns = vec![
        TableColumn::new("name", "Name", name),
        TableColumn::new("size", "Size", size),
        TableColumn::new("kind", "Kind", kind),
    ];
    let table = TableState::new(columns);
    Harness::new(Files { table, direction }).size(400, 300)
}

/// How far the right end of each cell of the first row, then of each header, is from the right edge of the window.
fn from_right(h: &mut Harness<Files>) -> ([f32; 3], [f32; 3]) {
    let mut ends = |prefix: &str| {
        ["name", "size", "kind"].map(|key| {
            400.0
                - h.rect(format!("{prefix}-{key}").as_str())
                    .expect("a node of the table")
                    .right()
        })
    };
    (ends("files-cell-0"), ends("files-head"))
}

#[test]
fn narrow_columns_stand_at_the_right_and_a_press_finds_the_header_under_it() {
    let mut h = files([100.0, 60.0, 80.0], Rtl);
    assert_eq!(from_right(&mut h), ([1.0, 101.0, 161.0], [1.0, 101.0, 161.0]));
    let (cell, text) = (
        h.rect("files-cell-0-name").unwrap(),
        h.rect("files-cell-0-name-text").unwrap(),
    );
    assert!(text.right() > cell.right() - 20.0, "{text:?} at the right of {cell:?}");
    for (column, key) in ["name", "size", "kind"].into_iter().enumerate() {
        h.click(format!("files-head-{key}").as_str()).unwrap();
        assert_eq!(h.app().table.sort, Some((column, SortOrder::Ascending)));
        let (title, mark) = (
            h.rect(format!("files-title-{key}").as_str()).unwrap(),
            h.rect(format!("files-sort-{key}").as_str()).unwrap(),
        );
        assert!(mark.right() < title.x, "{mark:?} after {title:?}");
    }
    h.assert_clean();
}

#[test]
fn wide_columns_show_the_first_one_and_keep_it_in_place_while_another_is_made_wider() {
    let mut h = files([200.0, 200.0, 200.0], Rtl);
    let first = ([1.0, 201.0, 401.0], [1.0, 201.0, 401.0]);
    assert_eq!(from_right(&mut h), first);
    let grip = h.rect("files-resize-name").unwrap();
    assert!(
        (grip.x..grip.right()).contains(&199.0),
        "{grip:?} at the left edge of the column"
    );
    h.drag("files-resize-name", (grip.center().x - 30.0, 10.0)).unwrap();
    assert_eq!(h.app().table.columns[0].width, 230.0, "to the left is wider");
    assert_eq!(from_right(&mut h).0, [1.0, 231.0, 431.0]);

    h.scroll("files-body", -50.0, 0.0).unwrap();
    let scrolled = ([-49.0, 181.0, 381.0], [-49.0, 181.0, 381.0]);
    assert_eq!(from_right(&mut h), scrolled);
    h.click("files-row-3").unwrap();
    h.key(zelazo_app::Key::End).unwrap();
    assert_eq!(h.app().table.selected, Some(99));
    let last = h.rect("files-cell-99-name").unwrap();
    assert_eq!(400.0 - last.right(), -49.0, "going to a row moves nothing sideways");
    h.assert_clean();
}

#[test]
fn a_header_dragged_to_the_left_takes_its_column_after_the_next_one() {
    let mut h = files([100.0, 60.0, 80.0], Rtl);
    h.drag("files-head-name", (260.0, 10.0)).unwrap();
    assert_eq!(h.app().table.order, [1, 0, 2]);
    h.drag("files-head-name", (380.0, 10.0)).unwrap();
    assert_eq!(h.app().table.order, [0, 1, 2]);
}

#[test]
fn a_table_that_changes_its_direction_shows_its_first_column() {
    let mut h = files([200.0, 200.0, 200.0], Ltr);
    assert_eq!(h.rect("files-head-name").unwrap().x, 1.0);
    h.send(Msg::Direction(Rtl));
    assert_eq!(from_right(&mut h).0[0], 1.0);
    h.click("files-head-size").unwrap();
    assert_eq!(h.app().table.sort, Some((1, SortOrder::Ascending)));
    h.assert_clean();
}
