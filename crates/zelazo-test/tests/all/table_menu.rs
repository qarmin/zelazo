//! The context menu of a table: of a row, of a header and of the room below the rows, by the button and by the key.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    TableColumn, TableInput, TableMenu, TableOutcome, TableSpot, TableState, TreeRow, TreeTableOutcome, TreeTableState,
    column, table,
};

struct Files {
    state: TreeTableState,
    rows: Vec<TreeRow>,
    as_tree: bool,
    menu: Option<TableMenu>,
}

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        self.menu = if self.as_tree {
            match self.state.apply(input, &self.rows) {
                TreeTableOutcome::Menu(menu) => Some(menu),
                _ => None,
            }
        } else {
            match self.state.table.apply(input) {
                TableOutcome::Menu(menu) => Some(menu),
                _ => None,
            }
        };
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        let state = &self.state;
        let files = table(cx, "files", "Files", &state.table.columns, self.rows.len(), 200.0);
        let files = if self.as_tree {
            files.tree_of_many(&self.rows, &state.tree)
        } else {
            files
                .sorted(state.table.sort)
                .selects_many(&state.table.chosen)
                .reveal_selected(state.table.reveal)
        };
        let files = files
            .hears_menu(true)
            .build(|row, _| format!("file {row}"), |input| input);
        column(cx, "page", Space::Md, [files])
    }
}

fn harness(as_tree: bool, count: usize) -> Harness<Files> {
    let columns = ["name", "size"].map(|key| TableColumn::new(key, key, 100.0));
    let row = |index| TreeRow {
        id: format!("file {index}"),
        label: format!("file {index}"),
        depth: 0,
        has_children: false,
        expanded: false,
    };
    let files = Files {
        state: TreeTableState::new(TableState::new(columns.into())),
        rows: (0..count).map(row).collect(),
        as_tree,
        menu: None,
    };
    Harness::new(files).size(320, 260)
}

fn chosen(h: &Harness<Files>) -> Vec<usize> {
    let files = h.app();
    if files.as_tree {
        let is_chosen = |row: &usize| files.state.tree.chosen.contains(&format!("file {row}"));
        (0..files.rows.len()).filter(is_chosen).collect()
    } else {
        files.state.table.chosen.rows().collect()
    }
}

fn menu_on(h: &Harness<Files>) -> Option<TableSpot> {
    h.app().menu.map(|menu| menu.on)
}

#[test]
fn a_menu_selects_the_row_it_is_on_and_keeps_a_selection_it_is_in() {
    for as_tree in [false, true] {
        let mut h = harness(as_tree, 4);
        h.context_click("files-row-1").unwrap();
        assert_eq!((menu_on(&h), chosen(&h)), (Some(TableSpot::Row(1)), vec![1]));
        h.click_with("files-row-3", Modifiers::SHIFT).unwrap();
        h.context_click("files-row-2").unwrap();
        assert_eq!((menu_on(&h), chosen(&h)), (Some(TableSpot::Row(2)), vec![1, 2, 3]));
        h.context_click("files-row-0").unwrap();
        assert_eq!(chosen(&h), [0]);
        h.key(Key::Down).unwrap();
        assert_eq!(chosen(&h), [1], "the keys go on from the row of the menu");
        h.assert_clean();
    }
}

#[test]
fn the_menu_key_asks_for_the_one_of_the_selected_row() {
    let mut h = harness(false, 40);
    h.click("files-row-2").unwrap();
    h.press_key(Key::ContextMenu, Modifiers::NONE).unwrap();
    let row = h.rect("files-row-2").unwrap();
    let menu = h.app().menu.unwrap();
    assert_eq!(menu.on, TableSpot::Row(2));
    assert!(menu.y > row.y && menu.y < row.bottom());
}

#[test]
fn the_menu_key_in_a_sorted_table_is_for_its_row_and_on_a_title_for_the_column() {
    let mut h = harness(false, 40);
    h.click("files-head-size").unwrap();
    h.click("files-row-2").unwrap();
    h.key(Key::ContextMenu).unwrap();
    assert_eq!(menu_on(&h), Some(TableSpot::Row(2)));
    h.focus("files-head-name").unwrap();
    h.key(Key::ContextMenu).unwrap();
    assert_eq!(menu_on(&h), Some(TableSpot::Header(Some(0))));
    assert_eq!(chosen(&h), [2]);
}

#[test]
fn a_header_and_the_room_below_the_rows_have_menus_that_leave_the_selection_alone() {
    let mut h = harness(false, 2);
    h.click("files-row-1").unwrap();
    h.context_click("files-head-size").unwrap();
    assert_eq!(menu_on(&h), Some(TableSpot::Header(Some(1))));
    let table = h.rect("files").unwrap();
    h.context_click(Selector::Point(table.x + 20.0, table.bottom() - 10.0))
        .unwrap();
    assert_eq!(menu_on(&h), Some(TableSpot::Blank));
    assert_eq!(chosen(&h), [1]);
    assert!(h.app().state.table.sort.is_none());
}

#[test]
fn a_row_cut_by_the_edge_stays_where_it_is_under_its_menu() {
    let mut h = harness(false, 40);
    h.scroll("files-body", 0.0, 13.0).unwrap();
    let before = h.rect("files-row-1").unwrap().y;
    let top = h.rect("files-body").unwrap().y;
    h.context_click(Selector::Point(20.0, top + 3.0)).unwrap();
    assert!(matches!(menu_on(&h), Some(TableSpot::Row(_))));
    assert_eq!(h.rect("files-row-1").unwrap().y.to_bits(), before.to_bits());
}
