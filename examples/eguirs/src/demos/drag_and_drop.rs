use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Cursor, FlexDirection, LayoutStyle, Style,
    tokens::{color, radius},
};
use zelazo_widgets::{column, label, muted, row};

use super::canvas::sized;

const COLUMN_WIDTH: f32 = 120.0;
const ITEM_WIDTH: f32 = 110.0;
const ROW_HEIGHT: f32 = 30.0;
const MIN_HEIGHT: f32 = 170.0;
const ITEMS: [&[&str]; 3] = [
    &["Item A", "Item B", "Item C", "Item D"],
    &["Item E", "Item F", "Item G"],
    &["Item H", "Item I", "Item J", "Item K"],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Over { col: usize, row: usize, x: f32, y: f32 },
    Drop { col: usize, row: usize, x: f32, y: f32 },
    Cancel,
}

pub struct State {
    columns: Vec<Vec<String>>,
    /// Where the dragged item would land: column and the row it would be inserted at.
    target: Option<(usize, usize)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            columns: ITEMS
                .iter()
                .map(|items| items.iter().map(|item| (*item).to_owned()).collect())
                .collect(),
            target: None,
        }
    }
}

impl State {
    /// The column and insertion row under a pointer at (`x`, `y`) of the item at (`col`, `row`).
    fn landing(&self, col: usize, row: usize, x: f32, y: f32) -> (usize, usize) {
        let target_col = (col as f32 + ((x + COLUMN_WIDTH / 2.0) / COLUMN_WIDTH).floor() - 0.0)
            .clamp(0.0, (self.columns.len() - 1) as f32) as usize;
        let length = self.columns.get(target_col).map_or(0, Vec::len);
        let target_row = (row as f32 + (y / ROW_HEIGHT + 0.5).floor()).clamp(0.0, length as f32) as usize;
        (target_col, target_row)
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Over { col, row, x, y } => self.target = Some(self.landing(col, row, x, y)),
            Msg::Cancel => self.target = None,
            Msg::Drop { col, row, x, y } => {
                self.target = None;
                let (to_col, mut to_row) = self.landing(col, row, x, y);
                let Some(source) = self.columns.get_mut(col) else {
                    return;
                };
                if row >= source.len() {
                    return;
                }
                let item = source.remove(row);
                if to_col == col && to_row > row {
                    to_row -= 1;
                }
                if let Some(destination) = self.columns.get_mut(to_col) {
                    destination.insert(to_row.min(destination.len()), item);
                }
            }
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let gap = cx.space(Space::Xs);
        // One place more than the items, for the line that says where the dragged one would land.
        let places = 1 + self.columns.iter().map(Vec::len).max().unwrap_or(0);
        let height = MIN_HEIGHT.max(places as f32 * (ROW_HEIGHT + gap));
        let columns = self.columns.iter().enumerate().map(|(col, items)| {
            let cells = items.iter().enumerate().map(|(row, item)| {
                let border = if self.target == Some((col, row)) {
                    color::ACCENT
                } else {
                    color::BORDER
                };
                Element::container(format!("dd-item-{col}-{row}"))
                    .layout(sized(ITEM_WIDTH, ROW_HEIGHT))
                    .style(Style {
                        border: Some(border.into()),
                        radius: Some(radius::SM.into()),
                        ..Style::default()
                    })
                    .cursor(Cursor::Grab)
                    .on_drag(move |drag| Msg::Over {
                        col,
                        row,
                        x: drag.x,
                        y: drag.y,
                    })
                    .on_drop(move |drop| Msg::Drop {
                        col,
                        row,
                        x: drop.x,
                        y: drop.y,
                    })
                    .on_drag_cancel(Msg::Cancel)
                    .keeps_focus()
                    .child(label(&format!("dd-text-{col}-{row}"), item.clone()))
            });
            let end = (self.target == Some((col, items.len()))).then(|| muted(&format!("dd-end-{col}"), "insert here"));
            column(cx, &format!("dd-column-{col}"), Space::Xs, cells.chain(end)).layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap,
                ..sized(COLUMN_WIDTH, height)
            })
        });
        column(
            cx,
            "drag-and-drop",
            Space::Sm,
            [
                label(
                    "dd-note",
                    "This is a simple example of drag-and-drop. Drag items between columns.",
                ),
                row(cx, "dd-columns", Space::Sm, columns),
            ],
        )
    }
}
