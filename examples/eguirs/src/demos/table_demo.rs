use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{SortOrder, TableColumn, TableInput, TableOutcome, TableState, column, muted, table};

const ROWS: usize = 10_000;
const HEIGHT: f32 = 360.0;
const COLUMNS: [(&str, &str, f32); 4] = [
    ("row", "Row", 70.0),
    ("clicks", "Clicks", 90.0),
    ("text", "Text", 220.0),
    ("long", "Content", 260.0),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Table(TableInput),
}

pub struct State {
    table: TableState,
    order: Vec<usize>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            table: TableState::new(
                COLUMNS
                    .iter()
                    .map(|(key, title, width)| TableColumn::new(*key, *title, *width))
                    .collect(),
            ),
            order: (0..ROWS).collect(),
        }
    }
}

fn cell(source: usize, column: usize) -> String {
    match column {
        0 => source.to_string(),
        1 => ((source * 7919) % 100).to_string(),
        2 => format!("Thousands of rows of {}", source % 13),
        _ => "This cell may be very long. ".repeat(1 + source % 3),
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        let Msg::Table(input) = msg;
        if let TableOutcome::Sorted { column, order } = self.table.apply(input) {
            self.order.sort_by_cached_key(|&source| {
                let text = cell(source, column);
                (text.parse::<usize>().ok(), text, source)
            });
            if order == SortOrder::Descending {
                self.order.reverse();
            }
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "table-demo",
            Space::Sm,
            [
                muted(
                    "td-note",
                    "Click a header to sort, drag a separator to resize a column, use the arrow keys on a row.",
                ),
                table(cx, "td-table", "Table demo", &self.table.columns, ROWS, HEIGHT)
                    .selected(self.table.selected)
                    .sorted(self.table.sort)
                    .build(
                        |row, column| cell(self.order.get(row).copied().unwrap_or(row), column),
                        Msg::Table,
                    ),
            ],
        )
    }
}
