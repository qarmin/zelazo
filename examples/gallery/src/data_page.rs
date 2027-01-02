//! The Data page: a large tree beside a large table.

use std::collections::BTreeSet;

use zelazo_app::{ClipboardData, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, NodeKey, Size};
use zelazo_widgets::{
    BadgeKind, RowDrop, TreeInput, TreeOutcome, badge, button, checkbox, column, drag_picture, flatten_tree, row_wrap,
    table, tree_view,
};

use crate::{Gallery, Msg, fit};

pub struct Folder {
    pub id: String,
    pub children: Vec<Self>,
}

/// The tree of the Data page: this many folders with this many files each, to try a large hierarchy.
const TOP_FOLDERS: usize = 500;
const FILES_PER_FOLDER: usize = 100;
/// The folder the Data page opens.
pub(crate) const OPEN_FOLDER: &str = "folder 0001";
/// Rows of the table of the Data page.
const TABLE_ROWS: usize = 100_000;
const TREE: &str = "folders";

pub(crate) fn folders() -> Vec<Folder> {
    (1..=TOP_FOLDERS)
        .map(|top| {
            let id = format!("folder {top:04}");
            Folder {
                children: (1..=FILES_PER_FOLDER)
                    .map(|i| Folder {
                        id: format!("{id}/file {i:03}"),
                        children: Vec::new(),
                    })
                    .collect(),
                id,
            }
        })
        .collect()
}

/// A made-up planet for row `row`: the same numbers every time, spread so that columns look like data.
fn planet(row: usize, column: usize) -> String {
    match column {
        0 => format!("Planet {:06}", row + 1),
        1 => ((row * 7919) % 150).to_string(),
        _ => format!("{:.1}", 8.0 + ((row * 104_729) % 40_000) as f32 / 10.0),
    }
}

impl Gallery {
    pub(crate) fn flatten(&mut self) {
        self.tree_rows = flatten_tree(
            &self.folders,
            |folder| &folder.children,
            |folder| folder.id.clone(),
            |folder| folder.id.rsplit('/').next().unwrap_or_default().to_owned(),
            &self.tree.expanded,
        );
    }

    pub(crate) fn change_tree(&mut self, input: TreeInput) {
        if let TreeOutcome::Dropped(drop) = self.tree.apply(input, &self.tree_rows) {
            self.move_files(&drop);
        }
        self.flatten();
    }

    fn move_files(&mut self, drop: &RowDrop) {
        let Some(into) = drop.row.and_then(|row| self.tree_rows.get(row)) else {
            return;
        };
        let carried: BTreeSet<&str> = self.tree.carried().into_iter().collect();
        let mut files = Vec::new();
        for folder in &mut self.folders {
            files.extend(
                folder
                    .children
                    .extract_if(.., |file| carried.contains(file.id.as_str())),
            );
        }
        if let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == into.id) {
            folder.children.extend(files);
        }
    }

    /// Files only: a folder does not go into another one.
    fn carries_files(&self) -> bool {
        let is_folder = |id: &&str| self.folders.iter().any(|folder| folder.id == **id);
        let carried = self.tree.carried();
        !carried.is_empty() && !carried.iter().any(is_folder)
    }

    /// How many files go along, beside the pointer.
    pub(crate) fn carried_files(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        drag_picture(cx, "carried-files", |carried| {
            let files = self.tree.carried();
            let name = match files.as_slice() {
                [one] => one.rsplit('/').next().unwrap_or_default().to_owned(),
                files => format!("{} files", files.len()),
            };
            (carried.from.as_str() == TREE && self.carries_files())
                .then(|| badge(cx, "carried-files-name", name, BadgeKind::Info))
        })
    }

    /// The selected planet under the titles of the columns: cells for a spreadsheet, tabs for anything else.
    pub(crate) fn copy_planet(&self) -> Task<Msg> {
        let Some(planet_row) = self.table.selected else {
            return Task::none();
        };
        let titles: Vec<&str> = self.table.columns.iter().map(|column| column.title.as_str()).collect();
        let cells: Vec<String> = (0..titles.len()).map(|column| planet(planet_row, column)).collect();
        let html = format!(
            "<table><tr><th>{}</th></tr><tr><td>{}</td></tr></table>",
            titles.join("</th><th>"),
            cells.join("</td><td>")
        );
        let text = format!("{}\n{}", titles.join("\t"), cells.join("\t"));
        Task::copy_data_to_clipboard([ClipboardData::html(html), ClipboardData::text(text)])
    }

    pub(crate) fn data(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let planets = table(cx, "planets", "Planets", &self.table.columns, TABLE_ROWS, 260.0)
            .selected(self.table.selected)
            .sorted(self.table.sort)
            .order(&self.table.order)
            .reorderable(true)
            .build(planet, Msg::Table);
        let shown = self.table.columns.iter().enumerate().map(|(index, column)| {
            let key = NodeKey::joined("planets-show-", &column.key);
            checkbox(cx, key.as_str(), column.title.clone(), self.table.shows(index))
                .on_toggle(move |shown| Msg::ShowColumn(index, shown))
        });
        let planets = column(
            cx,
            "planets-and-columns",
            Space::Sm,
            [
                planets,
                row_wrap(cx, "planets-columns", Space::Md, shown),
                button(cx, "planets-copy", "Copy the planet")
                    .secondary()
                    .disabled(self.table.selected.is_none())
                    .on_press(Msg::CopyPlanet),
            ],
        );
        let tree = tree_view(cx, TREE, "Folders", &self.tree_rows)
            .height(260.0)
            .selected(self.tree.selected_row(&self.tree_rows))
            .selects_many(&self.tree.chosen)
            .reveal_selected(self.tree.reveal)
            .sticky_parents(true)
            .carries_rows()
            .takes_on_rows(|row, from| {
                let folder = row
                    .and_then(|row| self.tree_rows.get(row))
                    .is_some_and(|row| row.depth == 0);
                folder && from.as_str() == TREE && self.carries_files()
            })
            .build(Msg::Tree);
        vec![
            Element::container("data")
                .layout(LayoutStyle {
                    gap: cx.space(Space::Md),
                    wrap: true,
                    ..LayoutStyle::default()
                })
                .child(Element::container("folders-box").layout(fixed(220.0)).child(tree))
                .child(
                    Element::container("planets-box")
                        .layout(fixed(fit::width(cx, 320.0)))
                        .child(planets),
                ),
        ]
    }
}

fn fixed(width: f32) -> LayoutStyle {
    LayoutStyle {
        direction: FlexDirection::Column,
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Auto,
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}
