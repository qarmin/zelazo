//! What a reader is told of the items of lists, tables, trees, tabs and menus.
#![cfg(feature = "accessibility")]

use accesskit::{Node, NodeId, Role};
use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_shell::access::{node_id, tree_update};
use zelazo_test::Harness;
use zelazo_widgets::{
    Date, DateInput, DatePickerState, MenuItem, TableColumn, TableInput, TableState, TreeInput, TreeRow, TreeState,
    column, context_menu, date_picker, label, select_list, table, tabs, tree_view, virtual_list,
};

const ROWS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Table,
    Lists,
    Tree,
    TableOfTree,
    Tabs,
    Menu,
    Days,
}

#[derive(Clone, Debug)]
enum Msg {
    Table(TableInput),
    Tree(TreeInput),
    Day(DateInput),
    Other,
}

struct Page {
    shown: Shown,
    table: TableState,
    row: usize,
    days: DatePickerState,
}

fn tree_rows() -> Vec<TreeRow> {
    [("src", 0), ("app", 1), ("main.rs", 2)]
        .map(|(name, depth)| TreeRow {
            id: name.to_owned(),
            label: name.to_owned(),
            depth,
            has_children: depth < 2,
            expanded: true,
        })
        .to_vec()
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Table(input) => drop(self.table.apply(input)),
            Msg::Tree(TreeInput::Select(row)) => self.row = row,
            Msg::Day(input) => drop(self.days.apply(input)),
            Msg::Tree(_) | Msg::Other => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let rows = tree_rows();
        let content = match self.shown {
            Shown::Table => vec![
                table(cx, "files", "Files", &self.table.columns, ROWS, 240.0)
                    .selects_many(&self.table.chosen)
                    .reveal_selected(self.table.reveal)
                    .build(|row, column| format!("cell {row}/{column}"), Msg::Table),
            ],
            Shown::Lists => vec![
                virtual_list(cx, "log", "Log", ROWS, 20.0)
                    .height(100.0)
                    .build(|row| label(&format!("line-{row}"), format!("Line {row}"))),
                select_list(cx, "short", "Short", ["One", "Two", "Three"], Some(1)).on_select(|_| Msg::Other),
            ],
            Shown::TableOfTree => vec![
                table(cx, "folders", "Folders", &self.table.columns, 0, 200.0)
                    .tree(&rows, &TreeState::default())
                    .build(|row, _| format!("folder {row}"), Msg::Table),
            ],
            Shown::Tree => vec![
                tree_view(cx, "tree", "Tree", &rows)
                    .height(200.0)
                    .selected(Some(self.row))
                    .build(Msg::Tree),
            ],
            Shown::Tabs => {
                vec![tabs(cx, "tabs", ["General", "Colors"], 0).on_select(label("page", "Page"), |_| Msg::Other)]
            }
            Shown::Menu => vec![context_menu(
                cx,
                "menu",
                (0.0, 0.0),
                [MenuItem::new("Copy"), MenuItem::new("Paste")],
                |_| Msg::Other,
                Msg::Other,
            )],
            Shown::Days => vec![
                date_picker(cx, "when", "When", self.days.shown)
                    .selected(self.days.selected)
                    .build(Msg::Day),
            ],
        };
        column(cx, "root", Space::Md, content)
    }
}

fn page(shown: Shown) -> Harness<Page> {
    let columns = vec![
        TableColumn::new("name", "Name", 120.0),
        TableColumn::new("size", "Size", 80.0),
    ];
    let page = Page {
        shown,
        table: TableState::new(columns),
        row: 1,
        days: DatePickerState::new(Date::new(2026, 12, 1).expect("a real day")),
    };
    Harness::new(page).size(400, 400)
}

fn told(h: &mut Harness<Page>, key: &str) -> Node {
    let (update, _) = tree_update(&h.tree().expect("a tree"), "Page");
    let id: NodeId = node_id(&key.into());
    let node = update.nodes.into_iter().find(|(node, _)| *node == id);
    node.unwrap_or_else(|| panic!("{key} is told")).1
}

/// The place from 0 and the depth, and of how many it is one.
fn place(h: &mut Harness<Page>, key: &str, holder: &str) -> (Option<usize>, Option<usize>) {
    (told(h, key).position_in_set(), told(h, holder).size_of_set())
}

#[test]
fn a_table_of_many_rows_says_which_one_the_keys_are_at_and_what_is_in_it() {
    let mut h = page(Shown::Table);
    h.click("files-row-2").unwrap();
    let files = told(&mut h, "files");
    assert!(files.is_multiselectable());
    assert_eq!(files.active_descendant(), Some(node_id(&"files-row-2".into())));
    h.press_key(Key::Down, Modifiers::CTRL).unwrap();
    assert_eq!(
        told(&mut h, "files").active_descendant(),
        Some(node_id(&"files-row-3".into())),
        "the cursor alone"
    );
    let row = told(&mut h, "files-row-3");
    assert_eq!((row.role(), row.label()), (Role::Row, Some("cell 3/0 cell 3/1")));
    assert_eq!(
        (row.is_selected(), told(&mut h, "files-row-2").is_selected()),
        (None, Some(true))
    );
    assert_eq!(place(&mut h, "files-row-3", "files"), (Some(3), Some(ROWS)));
    assert_eq!(told(&mut h, "files-header-strip").position_in_set(), None);
    h.assert_clean();
}

#[test]
fn rows_built_only_in_sight_are_told_out_of_all_and_built_ones_are_counted() {
    let mut h = page(Shown::Lists);
    assert_eq!(place(&mut h, "log-row-3", "log"), (Some(3), Some(ROWS)));
    assert!(!told(&mut h, "log").is_multiselectable());
    h.scroll("log", 0.0, 2000.0).unwrap();
    assert_eq!(place(&mut h, "log-row-101", "log"), (Some(101), Some(ROWS)));
    assert_eq!(place(&mut h, "short-2", "short"), (Some(2), Some(3)));
    h.assert_clean();
}

#[test]
fn tabs_and_menu_items_are_counted_and_tree_rows_have_a_depth() {
    let mut h = page(Shown::Tabs);
    assert_eq!(place(&mut h, "tabs-tab-1", "tabs-tabs"), (Some(1), Some(2)));
    let mut h = page(Shown::Menu);
    assert_eq!(place(&mut h, "menu-item-1", "menu"), (Some(1), Some(2)));
    let mut h = page(Shown::Tree);
    let row = told(&mut h, "tree-row-2");
    assert_eq!((row.level(), row.position_in_set()), (Some(2), None));
    assert_eq!(
        told(&mut h, "tree").active_descendant(),
        Some(node_id(&"tree-row-1".into()))
    );
    h.assert_clean();
}

#[test]
fn the_keys_in_a_month_tell_the_day_they_reached() {
    let mut h = page(Shown::Days);
    h.click("when-day-8").unwrap();
    h.press_key(Key::Right, Modifiers::default()).unwrap();
    let day = told(&mut h, "when-days").active_descendant();
    assert_eq!(day, Some(node_id(&"when-day-9".into())));
    assert_eq!(told(&mut h, "when-day-9").label(), Some("2026-12-09"));
    h.assert_clean();
}

#[test]
fn a_row_of_a_table_that_is_a_tree_has_its_place_and_its_depth() {
    let mut h = page(Shown::TableOfTree);
    let row = told(&mut h, "folders-row-2");
    assert_eq!((row.level(), row.position_in_set()), (Some(2), Some(2)));
    assert_eq!(row.is_expanded(), None);
    assert_eq!(told(&mut h, "folders-row-1").is_expanded(), Some(true));
    assert_eq!(told(&mut h, "folders").size_of_set(), Some(3));
}
