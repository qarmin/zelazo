//! The titles of a table's columns by the keyboard: one Tab stop walked by the arrows, sorting, moving, widths.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::Harness;
use zelazo_widgets::{CellAt, TableColumn, TableInput, TableState, button, column, table, text_input};

const ROWS: usize = 50;
const FILTERS: f32 = 40.0;

struct Files {
    state: TableState,
    direction: WritingDirection,
    filters: bool,
    cells: bool,
    disabled: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Table(TableInput),
    Other,
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Table(input) = msg {
            self.state.apply(input);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| {
            let filter = |at: CellAt<'_>| {
                (self.filters && at.index < 2).then(|| {
                    let name = if at.index == 0 { "filter-0" } else { "filter-1" };
                    text_input(cx, name, name, "").build().on_change(|_| Msg::Other)
                })
            };
            let mut files = table(cx, "files", "Files", &self.state.columns, ROWS, 200.0)
                .order(&self.state.order)
                .reorderable(true)
                .sorted(self.state.sort)
                .selected(self.state.selected)
                .disabled(self.disabled);
            if self.cells {
                files = files.selects_cells(&self.state.cells);
            }
            let height = if self.filters { FILTERS } else { 0.0 };
            let text = |row: usize, at: CellAt<'_>| Element::text(format!("t-{row}-{}", at.key), at.key.to_owned());
            let files = files.build_cells_under(height, filter, text, Msg::Table);
            let before = button(cx, "before", "Before").on_press(Msg::Other);
            let after = button(cx, "after", "After").on_press(Msg::Other);
            column(cx, "page", Space::Md, [before, files, after])
        })
    }
}

fn files(widths: &[f32]) -> Files {
    let columns = (widths.iter().enumerate())
        .map(|(at, &width)| TableColumn::new(format!("c{at}"), format!("Column {at}"), width))
        .collect();
    Files {
        state: TableState::new(columns),
        direction: WritingDirection::Ltr,
        filters: false,
        cells: false,
        disabled: false,
    }
}

fn opened(files: Files) -> Harness<Files> {
    Harness::new(files).size(420, 340)
}

fn focus(h: &Harness<Files>) -> String {
    h.runtime().ui().focus.as_ref().map_or_default(ToString::to_string)
}

/// Where the focus is after each of the keys.
fn walk(h: &mut Harness<Files>, keys: &[(Key, Modifiers)]) -> Vec<String> {
    keys.iter()
        .map(|&(key, modifiers)| {
            h.press_key(key, modifiers).expect("a key");
            h.tree().expect("a frame");
            focus(h)
        })
        .collect()
}

fn plain(keys: &[Key]) -> Vec<(Key, Modifiers)> {
    keys.iter().map(|&key| (key, Modifiers::NONE)).collect()
}

const TAB: (Key, Modifiers) = (Key::Tab, Modifiers::NONE);
const BACK_TAB: (Key, Modifiers) = (Key::Tab, Modifiers::SHIFT);

#[test]
fn tab_stops_once_at_the_titles_and_the_arrows_walk_them() {
    let mut h = opened(files(&[120.0, 80.0, 100.0]));
    assert_eq!(
        walk(&mut h, &[TAB, TAB, TAB, TAB]),
        ["before", "files", "files-head-c0", "after"]
    );
    assert_eq!(walk(&mut h, &[BACK_TAB]), ["files-head-c0"]);
    let keys = plain(&[Key::Right, Key::Right, Key::Right, Key::Left, Key::Home, Key::End]);
    let heads = ["c1", "c2", "c2", "c1", "c0", "c2"].map(|column| format!("files-head-{column}"));
    assert_eq!(walk(&mut h, &keys), heads);
    assert_eq!(walk(&mut h, &[TAB, BACK_TAB]), ["after", "files-head-c0"]);
    assert_eq!(h.app().state.selected, None, "the rows heard none of it");
    assert_eq!(walk(&mut h, &plain(&[Key::Down, Key::Down])), ["files", "files"]);
    assert_eq!(h.app().state.selected, Some(0));
    h.assert_clean();
}

#[test]
fn enter_sorts_by_the_title_and_tab_comes_back_to_it() {
    let mut h = opened(files(&[120.0, 80.0, 100.0]));
    walk(&mut h, &[TAB, TAB, TAB, (Key::Right, Modifiers::NONE)]);
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().state.sort.map(|(column, _)| column), Some(1));
    let first = h.app().state.sort;
    h.key(Key::Space).unwrap();
    assert_ne!(h.app().state.sort, first, "again turns the order round");
    assert_eq!(walk(&mut h, &[TAB, BACK_TAB]), ["after", "files-head-c1"]);
    h.assert_clean();
}

#[test]
fn a_press_on_a_title_sorts_once_and_gives_the_rows_the_keys() {
    let mut h = opened(files(&[120.0, 80.0]));
    h.click("files-head-c1").unwrap();
    assert_eq!(h.app().state.sort, Some((1, zelazo_widgets::SortOrder::Ascending)));
    assert_eq!(focus(&h), "files");
}

#[test]
fn alt_moves_the_column_and_shift_its_edge() {
    let mut h = opened(files(&[120.0, 80.0, 100.0]));
    h.focus("files-head-c0").unwrap();
    for _ in 0..3 {
        h.press_key(Key::Right, Modifiers::ALT).unwrap();
    }
    assert_eq!(h.app().state.order, [1, 2, 0]);
    h.press_key(Key::Left, Modifiers::ALT).unwrap();
    assert_eq!(h.app().state.order, [1, 0, 2]);
    assert_eq!(focus(&h), "files-head-c0");
    h.press_key(Key::Right, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().state.columns[0].width, 130.0);
    for _ in 0..20 {
        h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    }
    assert_eq!(h.app().state.columns[0].width, zelazo_widgets::MIN_COLUMN_WIDTH);
    h.click("files-head-c1").unwrap();
    assert!(h.app().state.sort.is_some(), "a move by keys is no drag held on");
    h.assert_clean();
}

#[test]
fn from_right_to_left_the_arrows_go_where_they_point() {
    let mut h = opened(Files {
        direction: WritingDirection::Rtl,
        ..files(&[120.0, 80.0, 100.0])
    });
    h.focus("files-head-c0").unwrap();
    assert_eq!(
        walk(&mut h, &plain(&[Key::Left, Key::Right])),
        ["files-head-c1", "files-head-c0"]
    );
    h.press_key(Key::Left, Modifiers::ALT).unwrap();
    assert_eq!(h.app().state.order, [1, 0, 2]);
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().state.columns[0].width, 130.0);
}

/// The left and the right edge of a node.
fn span(h: &mut Harness<Files>, key: &str) -> (f32, f32) {
    let tree = h.tree().expect("a frame");
    let node = tree.nodes.iter().find(|node| node.key.as_str() == key);
    let rect = node.unwrap_or_else(|| panic!("no node {key}")).rect;
    (rect.x, rect.x + rect.width)
}

#[test]
fn the_titles_of_many_columns_are_walked_to_the_last_and_a_moved_one_stays_in_sight() {
    let mut h = opened(files(&[120.0; 60]));
    h.focus("files-head-c0").unwrap();
    assert_eq!(
        walk(&mut h, &plain(&[Key::End, Key::Left])),
        ["files-head-c59", "files-head-c58"]
    );
    let table = span(&mut h, "files");
    let shows = |(left, right): (f32, f32)| left >= table.0 && right <= table.1;
    assert!(shows(span(&mut h, "files-head-c58")));
    assert_eq!(walk(&mut h, &plain(&[Key::Home])), ["files-head-c0"]);
    for _ in 0..10 {
        h.press_key(Key::Right, Modifiers::ALT).unwrap();
        assert!(shows(span(&mut h, "files-head-c0")));
    }
    h.scroll("files-body", 4000.0, 0.0).unwrap();
    h.advance(1000);
    assert_eq!(
        walk(&mut h, &plain(&[Key::Right])),
        ["files-head-c11"],
        "scrolled away by the wheel"
    );
    h.assert_clean();
}

#[test]
fn titles_that_stand_still_come_first_and_the_fields_under_them_after_the_titles() {
    let mut frozen = files(&[120.0, 80.0, 100.0]);
    frozen.state.columns[0].frozen = true;
    frozen.filters = true;
    let mut h = opened(frozen);
    assert_eq!(
        walk(&mut h, &[TAB, TAB, TAB, TAB, TAB, TAB]),
        ["before", "files", "files-head-c0", "filter-0", "filter-1", "after"]
    );
    h.focus("files-head-c0").unwrap();
    assert_eq!(
        walk(&mut h, &plain(&[Key::Right, Key::End])),
        ["files-head-c1", "files-head-c2"]
    );
    h.assert_clean();
}

#[test]
fn the_cells_leave_the_arrows_to_a_title_and_a_disabled_table_has_no_stop() {
    let mut h = opened(Files {
        cells: true,
        ..files(&[120.0, 80.0, 100.0])
    });
    h.focus("files-head-c0").unwrap();
    assert_eq!(walk(&mut h, &plain(&[Key::Right])), ["files-head-c1"]);
    assert_eq!(h.app().state.cells.cursor(), None);
    let mut h = opened(Files {
        disabled: true,
        ..files(&[120.0, 80.0])
    });
    assert_eq!(walk(&mut h, &[TAB, TAB]), ["before", "after"]);
}
