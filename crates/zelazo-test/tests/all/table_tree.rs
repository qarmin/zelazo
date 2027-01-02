//! A table whose rows are a tree: folders with their sizes, opened by the mark, by the keys and by what is dragged.

use zelazo_app::{App, DRAG_REST_MS, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Extent, Role, WritingDirection};
use zelazo_test::{DesignRules, Harness, Selector, TreeNode};
use zelazo_widgets::{
    SortOrder, TableColumn, TableInput, TableState, TreeRow, TreeTableOutcome, TreeTableState, button, column,
    flatten_tree, table,
};

struct Folder {
    name: &'static str,
    size: u32,
    inside: Vec<Self>,
}

fn folder(name: &'static str, size: u32, inside: Vec<Folder>) -> Folder {
    Folder { name, size, inside }
}

fn disk() -> Vec<Folder> {
    vec![
        folder(
            "home",
            90,
            vec![
                folder("music", 30, Vec::new()),
                folder("films", 60, vec![folder("holiday", 60, Vec::new())]),
            ],
        ),
        folder("usr", 40, vec![folder("lib", 35, Vec::new())]),
        folder("swapfile", 8, Vec::new()),
    ]
}

fn sort(folders: &mut [Folder], order: SortOrder) {
    folders.sort_by_key(|folder| folder.size);
    if order == SortOrder::Descending {
        folders.reverse();
    }
    for folder in folders {
        sort(&mut folder.inside, order);
    }
}

struct Disk {
    folders: Vec<Folder>,
    rows: Vec<TreeRow>,
    state: TreeTableState,
    many: bool,
    direction: WritingDirection,
    opened: Option<String>,
}

impl Disk {
    fn flatten(&mut self) {
        self.rows = flatten_tree(
            &self.folders,
            |folder| &folder.inside,
            |folder| folder.name.to_owned(),
            |folder| folder.name.to_owned(),
            &self.state.tree.expanded,
        );
    }

    fn size(folders: &[Folder], name: &str) -> Option<u32> {
        folders.iter().find_map(|folder| {
            (folder.name == name)
                .then_some(folder.size)
                .or_else(|| Self::size(&folder.inside, name))
        })
    }
}

impl App for Disk {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        match self.state.apply(input, &self.rows) {
            TreeTableOutcome::Changed | TreeTableOutcome::Menu(_) | TreeTableOutcome::Dropped(_) => {}
            TreeTableOutcome::Sorted { order, .. } => sort(&mut self.folders, order),
            TreeTableOutcome::Activated(id) => self.opened = Some(id),
        }
        self.flatten();
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        cx.directed(self.direction, |cx| {
            let state = &self.state;
            let files = table(cx, "files", "Files", &state.table.columns, 0, 240.0);
            let files = if self.many {
                files.tree_of_many(&self.rows, &state.tree)
            } else {
                files.tree(&self.rows, &state.tree)
            };
            let files = files
                .order(&state.table.order)
                .sorted(state.table.sort)
                .hears_letters(true);
            let cell = |row: usize, column: usize| {
                let Some(row) = self.rows.get(row) else {
                    return String::new();
                };
                match column {
                    0 => row.label.clone(),
                    _ => Self::size(&self.folders, &row.id).unwrap_or_default().to_string(),
                }
            };
            let thing = button(cx, "thing", "Thing").on_press(TableInput::DropBand).carries();
            column(cx, "page", Space::Md, [thing, files.build(cell, |input| input)])
        })
    }
}

fn harness_of(many: bool, direction: WritingDirection) -> Harness<Disk> {
    let columns = vec![
        TableColumn::new("name", "Name", 200.0),
        TableColumn::new("size", "Size", 80.0).at_end(),
    ];
    let mut disk = Disk {
        folders: disk(),
        rows: Vec::new(),
        state: TreeTableState::new(TableState::new(columns)),
        many,
        direction,
        opened: None,
    };
    disk.flatten();
    Harness::new(disk).size(400, 340)
}

fn harness() -> Harness<Disk> {
    harness_of(false, WritingDirection::Ltr)
}

fn shown(h: &Harness<Disk>) -> Vec<&str> {
    h.app().rows.iter().map(|row| row.id.as_str()).collect()
}

fn selected(h: &Harness<Disk>) -> Option<&str> {
    h.app().state.tree.selected.as_deref()
}

fn node(h: &mut Harness<Disk>, key: &str) -> TreeNode {
    let tree = h.tree().expect("a tree");
    tree.nodes
        .iter()
        .find(|node| node.key.as_str() == key)
        .expect("the node")
        .clone()
}

#[test]
fn the_mark_opens_a_row_and_the_rest_of_it_selects() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = harness_of(false, direction);
        h.click("files-row-0-mark").unwrap();
        assert_eq!(
            shown(&h),
            ["home", "music", "films", "usr", "swapfile"],
            "{direction:?}"
        );
        assert_eq!(selected(&h), None);
        h.click("files-row-2-mark").unwrap();
        assert_eq!(shown(&h), ["home", "music", "films", "holiday", "usr", "swapfile"]);
        h.click("files-cell-3-name-text").unwrap();
        assert_eq!(selected(&h), Some("holiday"));
        h.click("files-row-0-mark").unwrap();
        assert_eq!(shown(&h), ["home", "usr", "swapfile"]);
        assert_eq!(selected(&h), Some("home"), "what was selected went out of sight");
        h.click("files-row-2-mark").unwrap();
        assert_eq!(selected(&h), Some("swapfile"), "a leaf has no mark to press");
        h.assert_clean();
    }
}

#[test]
fn the_keys_open_close_and_walk_the_levels() {
    let mut h = harness();
    h.click("files-cell-0-size").unwrap();
    let mut press = |key: Key| {
        h.key(key).unwrap();
        (selected(&h).unwrap().to_owned(), h.app().rows.len())
    };
    assert_eq!(press(Key::Right), ("home".to_owned(), 5));
    assert_eq!(press(Key::Right), ("music".to_owned(), 5));
    assert_eq!(press(Key::Down), ("films".to_owned(), 5));
    assert_eq!(press(Key::Space), ("films".to_owned(), 6));
    assert_eq!(press(Key::Left), ("films".to_owned(), 5));
    assert_eq!(press(Key::Left), ("home".to_owned(), 5));
    assert_eq!(press(Key::Char('u')), ("usr".to_owned(), 5));
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().opened.as_deref(), Some("usr"));
    h.assert_clean();
}

#[test]
fn a_reader_is_told_how_deep_a_row_is_and_whether_it_is_open() {
    let mut h = harness();
    h.click("files-row-0-mark").unwrap();
    let told = |node: &TreeNode| (node.role, node.state.expanded, node.state.extent.as_deref().copied());
    let branch = |at, level| Some(Extent::Branch { at, level });
    assert_eq!(
        told(&node(&mut h, "files-row-0")),
        (Role::Row, Some(true), branch(0, 0))
    );
    assert_eq!(told(&node(&mut h, "files-row-1")), (Role::Row, None, branch(1, 1)));
    assert_eq!(
        told(&node(&mut h, "files-row-2")),
        (Role::Row, Some(false), branch(2, 1))
    );
    let left = |h: &mut Harness<Disk>, row: usize| node(h, &format!("files-cell-{row}-name-text")).rect.x;
    assert!(left(&mut h, 1) > left(&mut h, 0) + 8.0);
    assert_eq!(left(&mut h, 1).to_bits(), left(&mut h, 2).to_bits());
}

#[test]
fn a_sort_keeps_the_open_rows_and_the_selection() {
    let mut h = harness();
    h.click("files-row-0-mark").unwrap();
    h.click("files-cell-2-name").unwrap();
    h.click("files-head-size").unwrap();
    assert_eq!(shown(&h), ["swapfile", "usr", "home", "music", "films"]);
    assert_eq!(selected(&h), Some("films"));
    assert!(node(&mut h, "files-row-4").state.selected);
}

#[test]
fn the_marks_go_with_the_column_shown_first() {
    let mut h = harness();
    h.send(TableInput::MoveColumn { column: 0, to: 1 });
    h.click("files-row-0-mark").unwrap();
    assert_eq!(h.app().rows.len(), 5);
    let mark = node(&mut h, "files-row-1-mark").rect;
    let size = node(&mut h, "files-cell-1-size").rect;
    assert!(mark.x >= size.x && mark.x + mark.width <= size.x + size.width);
}

#[test]
fn many_rows_are_selected_and_a_closed_row_takes_those_in_it_out() {
    let mut h = harness_of(true, WritingDirection::Ltr);
    h.click("files-row-0-mark").unwrap();
    h.click("files-cell-1-name").unwrap();
    h.click_with("files-cell-3-name", Modifiers::SHIFT).unwrap();
    let chosen = |h: &Harness<Disk>| h.app().state.tree.chosen.iter().cloned().collect::<Vec<_>>();
    assert_eq!(chosen(&h), ["films", "music", "usr"]);
    for (row, is_selected) in [(0, false), (1, true), (2, true), (3, true), (4, false)] {
        assert_eq!(
            node(&mut h, &format!("files-row-{row}")).state.selected,
            is_selected,
            "{row}"
        );
    }
    assert!(node(&mut h, "files-row-3").state.current);
    h.click("files-row-0-mark").unwrap();
    assert_eq!(chosen(&h), ["usr"]);
    h.assert_clean();
}

#[test]
fn something_carried_that_stays_over_a_closed_row_opens_it() {
    let mut h = harness();
    let thing = node(&mut h, "thing").rect.center();
    let home = node(&mut h, "files-row-0").rect.center();
    h.press_down(Selector::Point(thing.x, thing.y)).unwrap();
    h.drag_to(home.x, home.y).unwrap();
    h.advance(DRAG_REST_MS);
    assert_eq!(shown(&h), ["home", "music", "films", "usr", "swapfile"]);
}

#[test]
fn a_deep_row_in_a_narrow_column_keeps_its_mark_and_the_start_of_its_name() {
    let mut h = harness();
    h.send(TableInput::Resize {
        column: 0,
        width: 80.0,
        per_part: 0.0,
    });
    h.click("files-row-0-mark").unwrap();
    h.click("files-row-2-mark").unwrap();
    let text = node(&mut h, "files-cell-3-name-text").rect;
    let cell = node(&mut h, "files-cell-3-name").rect;
    assert!(
        text.width >= 24.0 && text.x + text.width <= cell.x + cell.width,
        "{text:?} in {cell:?}"
    );
    let lints = h.design_lints(&DesignRules::desktop()).unwrap();
    assert!(lints.is_empty(), "{lints:?}");
}
