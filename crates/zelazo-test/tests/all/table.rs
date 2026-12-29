//! The table widget through the harness: virtual rows, selection by pointer and keys, sorting, resizing by drag.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, TreeDump};
use zelazo_theme::ControlSizes;
use zelazo_widgets::{SortOrder, TableColumn, TableInput, TableOutcome, TableState, column, table};

const ROWS: usize = 100_000;

struct Files {
    state: TableState,
    /// Row order after sorting: what the table shows at row `i` is file `order[i]`.
    order: Vec<usize>,
    opened: Option<usize>,
    name_suffix: &'static str,
}

impl Files {
    fn new() -> Self {
        Self {
            state: TableState::new(vec![
                TableColumn::new("name", "Name", 160.0),
                TableColumn::new("size", "Size", 90.0),
                TableColumn::new("kind", "Kind", 120.0),
            ]),
            order: (0..ROWS).collect(),
            opened: None,
            name_suffix: "",
        }
    }
}

fn size_of(file: usize) -> usize {
    (file * 7919) % 100_000
}

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        match self.state.apply(input) {
            TableOutcome::Sorted { column, order } => {
                match column {
                    1 => self.order.sort_by_key(|&file| size_of(file)),
                    _ => self.order.sort_unstable(),
                }
                if order == SortOrder::Descending {
                    self.order.reverse();
                }
            }
            TableOutcome::Activated(row) => self.opened = Some(row),
            TableOutcome::Changed | TableOutcome::Typed { .. } | TableOutcome::Menu(_) => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        let files = table(cx, "files", "Files", &self.state.columns, ROWS, 240.0)
            .selected(self.state.selected)
            .sorted(self.state.sort)
            .reveal_selected(self.state.reveal)
            .build(
                |row, column| {
                    let file = self.order.get(row).copied().unwrap_or_default();
                    match column {
                        0 => format!("file_{file:06}.txt{}", self.name_suffix),
                        1 => format!("{} KB", size_of(file)),
                        _ => "Text document".to_owned(),
                    }
                },
                |input| input,
            );
        column(cx, "page", Space::Md, [files])
    }
}

fn rect(tree: &TreeDump, key: &str) -> zelazo_layout::Rect {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .map_or_else(|| panic!("no node {key}"), |n| n.rect)
}

fn text(tree: &TreeDump, key: &str) -> Option<String> {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .and_then(|n| n.text.clone())
}

fn harness() -> Harness<Files> {
    Harness::new(Files::new()).size(420, 300)
}

#[test]
fn only_visible_rows_are_nodes_and_the_table_is_clean() {
    let mut h = harness();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let rows = tree
        .nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("files-row-"))
        .count();
    assert!(rows < 15, "{rows} rows built");
    assert_eq!(
        text(&tree, "files-cell-0-name-text").as_deref(),
        Some("file_000000.txt")
    );
    let header = rect(&tree, "files-head-size");
    let cell = rect(&tree, "files-cell-0-size");
    assert_eq!(
        (header.x, header.width),
        (cell.x, cell.width),
        "header and cells share the column"
    );
    h.assert_clean();
}

#[test]
fn a_press_selects_a_row_keys_move_it_and_the_view_follows() {
    let mut h = harness();
    let cell = rect(&h.tree().unwrap(), "files-cell-2-name");
    h.click(zelazo_test::Selector::Point(cell.x + 5.0, cell.y + 5.0))
        .unwrap();
    assert_eq!(h.app().state.selected, Some(2));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected, Some(3));
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected, Some(ROWS - 1));
    let tree = h.tree().unwrap();
    let last = rect(&tree, &format!("files-row-{}", ROWS - 1));
    let body = rect(&tree, "files-body");
    assert!(
        last.y >= body.y && last.bottom() <= body.bottom() + 0.5,
        "{last:?} in {body:?}"
    );
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().opened, Some(ROWS - 1));
    h.assert_clean();
}

#[test]
fn a_header_sorts_and_shows_the_order() {
    let mut h = harness();
    let header = rect(&h.tree().unwrap(), "files-head-size");
    h.click(zelazo_test::Selector::Point(header.x + 10.0, header.y + 10.0))
        .unwrap();
    assert_eq!(h.app().state.sort, Some((1, SortOrder::Ascending)));
    let tree = h.tree().unwrap();
    let sorted = tree.nodes.iter().find(|n| n.key.as_str() == "files-head-size").unwrap();
    assert_eq!(sorted.description.as_deref(), Some("Sorted ascending"));
    rect(&tree, "files-sort-size-mark");
    assert_eq!(text(&tree, "files-cell-0-size-text").as_deref(), Some("0 KB"));
    h.click(zelazo_test::Selector::Point(header.x + 10.0, header.y + 10.0))
        .unwrap();
    assert_eq!(h.app().state.sort, Some((1, SortOrder::Descending)));
    assert_eq!(
        text(&h.tree().unwrap(), "files-cell-0-size-text").as_deref(),
        Some("99999 KB")
    );
}

#[test]
fn dragging_a_grip_resizes_its_column_and_moves_the_next_ones() {
    let mut h = harness();
    let tree = h.tree().unwrap();
    let grip = rect(&tree, "files-resize-name");
    let before = rect(&tree, "files-head-size").x;
    let (x, y) = (grip.x + grip.width / 2.0, grip.y + grip.height / 2.0);
    h.drag(
        zelazo_test::Selector::Point(x, y),
        zelazo_test::Selector::Point(x + 40.0, y),
    )
    .unwrap();
    assert_eq!(h.app().state.columns[0].width, 200.0);
    let tree = h.tree().unwrap();
    assert_eq!(rect(&tree, "files-head-size").x, before + 40.0);
    assert_eq!(rect(&tree, "files-cell-0-size").x, before + 40.0);
    assert_eq!(h.cursor_at(x + 40.0, y), zelazo_ir::Cursor::ColResize);
    h.assert_clean();
}

#[test]
fn a_column_at_its_least_width_waits_until_the_pointer_is_back_over_its_edge() {
    let mut h = harness();
    let grip = h.rect("files-resize-name").unwrap().center();
    h.press_down((grip.x, grip.y)).unwrap();
    h.drag_to(-400.0, grip.y).unwrap();
    let least = h.app().state.columns[0].width;
    h.drag_to(-300.0, grip.y).unwrap();
    assert_eq!(h.app().state.columns[0].width, least);
    h.drag_to(grip.x, grip.y).unwrap();
    assert!(
        (h.app().state.columns[0].width - 160.0).abs() <= 5.0,
        "back but for where the grip is taken"
    );
}

#[test]
fn scrolling_sideways_moves_the_header_with_the_rows() {
    let mut h = Harness::new(Files::new()).size(260, 300);
    let before = rect(&h.tree().unwrap(), "files-head-kind").x;
    h.scroll("files-body", 50.0, 0.0).unwrap();
    let tree = h.tree().unwrap();
    assert_eq!(rect(&tree, "files-head-kind").x, before - 50.0);
    assert_eq!(rect(&tree, "files-cell-0-kind").x, before - 50.0);
    let sizes = ControlSizes::default();
    assert!(rect(&tree, "files-header").height >= sizes.table_header);
    assert!(rect(&tree, "files-row-0").height >= sizes.table_row);
}

#[test]
fn the_wheel_away_from_the_selected_row_shows_rows_where_it_scrolled() {
    let mut h = harness();
    h.send(TableInput::Select {
        row: 1,
        modifiers: Modifiers::NONE,
    });
    let body = rect(&h.tree().unwrap(), "files-body");
    h.scroll_at(body.x + 20.0, body.y + 20.0, 0.0, 5_000.0).unwrap();
    let tree = h.tree().unwrap();
    let visible: Vec<f32> = tree
        .nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("files-row-"))
        .map(|n| n.rect.y)
        .filter(|&y| y >= body.y - ControlSizes::default().table_row && y < body.bottom())
        .collect();
    assert!(visible.len() >= 7, "rows on screen after the wheel: {visible:?}");
}

#[test]
fn a_cell_text_wider_than_its_column_stays_on_one_line() {
    let mut files = Files::new();
    files.name_suffix = "-with-a-very-long-name-that-can-break-at-hyphens-and-does-not-fit-the-column";
    let mut h = Harness::new(files).size(420, 300);
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let cell = rect(&tree, "files-cell-0-name");
    let line = rect(&tree, "files-cell-0-name-text");
    assert!(line.height < cell.height, "the text wrapped: {line:?} in {cell:?}");
}
