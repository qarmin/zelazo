//! `Table::takes_rest`: a table as high as the room its column has left, in any window.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{FlexDirection, LayoutStyle};
use zelazo_test::Harness;
use zelazo_widgets::{TableColumn, TableInput, TableState, table};

struct Files(TableState);

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        self.0.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        let files = table(cx, "files", "Files", &self.0.columns, 1000, 100.0)
            .takes_rest()
            .selected(self.0.selected)
            .reveal_selected(self.0.reveal)
            .build(|row, _| format!("row {row}"), |input| input);
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children([
                Element::container("bar").height(40.0),
                files,
                Element::container("foot").height(20.0),
            ])
    }
}

#[test]
fn the_table_ends_where_the_foot_begins_and_builds_the_rows_that_show() {
    let mut ui = Harness::new(Files(TableState::new(vec![TableColumn::new("name", "Name", 200.0)]))).size(300, 400);
    for (width, height) in [(300, 400), (300, 700), (300, 250)] {
        ui.resize(width, height);
        ui.assert_clean();
        let (files, body, foot) = (ui.rect("files"), ui.rect("files-body"), ui.rect("foot"));
        let (files, body, foot) = (files.expect("table"), body.expect("rows"), foot.expect("foot"));
        assert_eq!((files.y, files.y + files.height), (40.0, height as f32 - 20.0));
        assert_eq!((foot.y, foot.height), (height as f32 - 20.0, 20.0));
        let rows = |ui: &mut Harness<Files>| {
            let tree = ui.tree().expect("a tree");
            let shown = tree
                .nodes
                .iter()
                .filter(|node| node.key.as_str().ends_with("-name-text"));
            shown.map(|node| node.rect.y + node.rect.height).fold(0.0, f32::max)
        };
        assert!(
            rows(&mut ui) >= body.y + body.height,
            "rows down to the edge at {height}"
        );
    }
    ui.press_key(Key::Tab, Modifiers::NONE).expect("a key");
    ui.press_key(Key::End, Modifiers::NONE).expect("a key");
    let last = ui.rect("files-cell-999-name").expect("the last row, in sight");
    let files = ui.rect("files").expect("table");
    assert!(last.y + last.height <= files.y + files.height, "{last:?} {files:?}");
}

#[test]
fn a_table_that_was_empty_when_it_was_first_shown_shows_all_its_columns_once_it_has_rows() {
    struct Filling {
        table: TableState,
        rows: usize,
    }
    impl App for Filling {
        type Msg = usize;

        fn update(&mut self, rows: usize) -> Task<usize> {
            self.rows = rows;
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<usize> {
            table(cx, "files", "Files", &self.table.columns, self.rows, 150.0)
                .build(|row, column| format!("cell {row} {column}"), |_| 0)
        }
    }
    let mut ui = Harness::new(Filling {
        table: TableState::new(vec![
            TableColumn::new("name", "Name", 80.0).grows(1.0),
            TableColumn::new("size", "Size", 60.0),
            TableColumn::new("kind", "Kind", 40.0).grows(2.0),
        ]),
        rows: 0,
    })
    .size(400, 200);
    let keys = ["name", "size", "kind"];
    let widths = |ui: &mut Harness<Filling>, part: &str| -> Vec<f32> {
        let width = |key| ui.rect(format!("files-{part}-{key}").as_str()).expect("a column").width;
        keys.map(width).to_vec()
    };
    let empty = widths(&mut ui, "head");
    ui.assert_clean();
    ui.send(50);
    assert_eq!(widths(&mut ui, "head"), empty);
    assert_eq!(widths(&mut ui, "cell-0"), empty);
    assert!(empty.iter().all(|width| *width >= 60.0), "{empty:?}");
    ui.assert_clean();
}
