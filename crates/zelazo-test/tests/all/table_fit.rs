//! A double click on the edge of a column makes it as wide as what is in it.

use zelazo_app::{App, Element, Modifiers, Task, ViewCx};
use zelazo_ir::WritingDirection::{self, Ltr, Rtl};
use zelazo_test::Harness;
use zelazo_widgets::{SortOrder, TableColumn, TableInput, TableState, label, table};

struct Files {
    table: TableState,
    direction: WritingDirection,
    name: &'static str,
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
                .sorted(self.table.sort)
                .reorderable(true)
                .order(&self.table.order);
            if self.whole_rows {
                return files.build_rows(|row| label(&format!("whole-{row}"), self.name), |input| input);
            }
            files.build(
                |row, column| match (row, column) {
                    (3, 0) => self.name.to_owned(),
                    (90, 0) => self.name.repeat(2),
                    _ => format!("{row}"),
                },
                |input| input,
            )
        })
    }
}

const NAME: &str = "a name longer than the column";

fn harness(direction: WritingDirection, name: &'static str) -> Harness<Files> {
    let files = Files {
        table: TableState::new(vec![
            TableColumn::new("name", "Name", 80.0),
            TableColumn::new("modified", "Last modified", 60.0),
            TableColumn::new("size", "Size", 90.0),
        ]),
        direction,
        name,
        whole_rows: false,
    };
    Harness::new(files).size(420, 260)
}

fn widths(h: &Harness<Files>) -> Vec<f32> {
    h.app().table.columns.iter().map(|column| column.width).collect()
}

/// The width a node takes in the last frame.
fn width(h: &mut Harness<Files>, key: &str) -> f32 {
    h.rect(key).expect("a node").width
}

#[test]
fn a_double_click_on_the_edge_shows_the_longest_cell_in_sight_whole_and_no_more() {
    for direction in [Ltr, Rtl] {
        let mut h = harness(direction, NAME);
        assert!(width(&mut h, "files-cell-3-name-text") < 80.0);
        h.double_click("files-resize-name").unwrap();
        let fitted = widths(&h)[0];
        let shown = width(&mut h, "files-cell-3-name-text");
        assert!(shown < fitted && fitted < shown + 30.0, "{shown} in {fitted}");
        h.app().table.columns.iter().skip(1).for_each(|column| {
            assert!(column.width <= 90.0, "only the one pressed");
        });
        let (x, y) = {
            let edge = h.rect("files-resize-name").unwrap().center();
            (edge.x, edge.y)
        };
        let outwards = if direction == Ltr { 60.0 } else { -60.0 };
        h.drag((x, y), (x + outwards, y)).unwrap();
        assert_eq!(widths(&h)[0], fitted + 60.0);
        assert_eq!(width(&mut h, "files-cell-3-name-text"), shown, "nothing was cut off");
        h.assert_clean();
    }
}

#[test]
fn a_column_is_never_fitted_narrower_than_its_title_with_the_mark_of_the_sort() {
    let mut h = harness(Ltr, NAME);
    h.double_click("files-resize-modified").unwrap();
    let plain = widths(&h)[1];
    let title = width(&mut h, "files-title-modified");
    assert!(title < plain, "{title} in {plain}");
    h.send(TableInput::Sort(1));
    assert_eq!(h.app().table.sort, Some((1, SortOrder::Ascending)));
    h.double_click("files-resize-modified").unwrap();
    assert!(widths(&h)[1] > plain, "room for the mark");
    assert_eq!(width(&mut h, "files-title-modified"), title);
    assert_eq!(
        h.app().table.sort,
        Some((1, SortOrder::Ascending)),
        "the edge sorts nothing"
    );
}

#[test]
fn a_hand_that_trembles_on_the_second_press_changes_nothing() {
    let mut h = harness(Ltr, NAME);
    let edge = h.rect("files-resize-name").unwrap().center();
    h.hover((edge.x, edge.y)).unwrap();
    h.press_at((edge.x, edge.y), Modifiers::NONE, 1).unwrap();
    h.release_at((edge.x, edge.y), 1).unwrap();
    h.press_at((edge.x, edge.y), Modifiers::NONE, 2).unwrap();
    h.drag_to(edge.x - 2.0, edge.y).unwrap();
    let fitted = widths(&h)[0];
    assert!(fitted > 80.0);
    h.drag_to(edge.x + 1.0, edge.y).unwrap();
    h.release_at((edge.x + 1.0, edge.y), 2).unwrap();
    assert_eq!(widths(&h)[0], fitted);
}

#[test]
fn a_column_is_fitted_no_wider_than_the_table_and_not_at_all_when_its_cells_are_unknown() {
    let mut h = harness(
        Ltr,
        "a name that goes on and on and on and on and on and on and on and on and on",
    );
    h.double_click("files-resize-name").unwrap();
    let table = width(&mut h, "files");
    assert!(
        (table - 2.0..=table).contains(&widths(&h)[0]),
        "{:?} in {table}",
        widths(&h)
    );

    let files = Files {
        table: TableState::new(vec![TableColumn::new("name", "Name", 80.0)]),
        direction: Ltr,
        name: NAME,
        whole_rows: true,
    };
    let mut h = Harness::new(files).size(420, 260);
    h.double_click("files-resize-name").unwrap();
    assert_eq!(widths(&h)[0], 80.0);
}
