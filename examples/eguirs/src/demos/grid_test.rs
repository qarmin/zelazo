use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::Track;
use zelazo_widgets::{column, grid, label, separator, slider};

const WORDS: [&str; 13] = [
    "random", "words", "in", "a", "random", "order", "that", "just", "keeps", "going", "with", "some", "more",
];
const MAX_COLS: usize = 5;
const MAX_ROWS: usize = 20;
const SLIDER_WIDTH: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Cols(f64),
    Rows(f64),
}

pub struct State {
    cols: usize,
    rows: usize,
}

impl Default for State {
    fn default() -> Self {
        Self { cols: 3, rows: 6 }
    }
}

fn phrase(row: usize, col: usize) -> String {
    let count = (row * 5 + col * 75) % WORDS.len();
    WORDS
        .iter()
        .cycle()
        .skip(row * 3 + col * 5)
        .take(count)
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Cols(cols) => self.cols = (cols as usize).min(MAX_COLS),
            Msg::Rows(rows) => self.rows = (rows as usize).min(MAX_ROWS),
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let cells = (0..self.rows).flat_map(|row| {
            (0..self.cols).map(move |col| {
                let text = if col == 0 {
                    format!("row {row}")
                } else {
                    phrase(row, col)
                };
                label(&format!("gt-{row}-{col}"), text)
            })
        });
        let grid = grid(cx, "gt-grid", vec![Track::Auto; self.cols.max(1)], Space::Xs, cells);
        column(
            cx,
            "grid-test",
            Space::Sm,
            [
                slider("gt-cols", "Columns", self.cols as f64, 0.0..=MAX_COLS as f64)
                    .step(1.0)
                    .width(SLIDER_WIDTH)
                    .on_change(Msg::Cols),
                slider("gt-rows", "Rows", self.rows as f64, 0.0..=MAX_ROWS as f64)
                    .step(1.0)
                    .width(SLIDER_WIDTH)
                    .on_change(Msg::Rows),
                separator("gt-rule"),
                grid,
            ],
        )
    }
}
