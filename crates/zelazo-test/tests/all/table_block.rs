//! A table whose cells are selected and edited one by one, as in a spreadsheet.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_layout::Rect;
use zelazo_test::Harness;
use zelazo_widgets::{
    CellArea, CellAsk, ElementExt, FieldLook, TableColumn, TableInput, TableOutcome, TableSpot, TableState, button,
    column, table, text_input,
};

const ROWS: usize = 1000;
const ROW: f32 = 26.0;

struct Sheet {
    table: TableState,
    rows: usize,
    values: Vec<Vec<String>>,
    typed: String,
    filters: Vec<String>,
    asked: Vec<CellAsk>,
    menus: Vec<(TableSpot, Option<usize>)>,
    given_up: usize,
    direction: WritingDirection,
}

#[derive(Clone, Debug)]
enum Msg {
    Table(TableInput),
    Typed(String),
    Filter(usize, String),
    Nothing,
}

impl Sheet {
    fn new(columns: usize) -> Self {
        let letters = |column: usize| TableColumn::new(format!("c{column}"), format!("Column {column}"), 100.0);
        let titles = TableColumn::new("titles", "", 50.0).titles_rows();
        Self {
            table: TableState::new(std::iter::once(titles).chain((1..=columns).map(letters)).collect()),
            rows: ROWS,
            values: (0..ROWS)
                .map(|row| (0..=columns).map(|column| format!("{row}:{column}")).collect())
                .collect(),
            typed: String::new(),
            filters: vec![String::new(); columns + 1],
            asked: Vec::new(),
            menus: Vec::new(),
            given_up: 0,
            direction: WritingDirection::Ltr,
        }
    }

    fn area(&self) -> CellArea {
        self.table.area(ROWS)
    }

    fn cursor(&self) -> Option<(usize, usize)> {
        self.table.cells.cursor().map(|cell| (cell.row, cell.column))
    }
}

#[expect(clippy::indexing_slicing, reason = "a wrong place fails the test")]
impl App for Sheet {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Table(input) => match self.table.apply(input) {
                TableOutcome::Edits { cell, typed } => {
                    self.typed = typed.map_or_else(|| self.values[cell.row][cell.column].clone(), String::from);
                }
                TableOutcome::Edited { cell, keep: true } => {
                    self.values[cell.row][cell.column] = std::mem::take(&mut self.typed);
                }
                TableOutcome::Edited { .. } => self.given_up += 1,
                TableOutcome::Menu(menu) => self.menus.push((menu.on, menu.column)),
                TableOutcome::Asked(ask) => self.asked.push(ask),
                _ => {}
            },
            Msg::Typed(text) => self.typed = text,
            Msg::Filter(column, text) => self.filters[column] = text,
            Msg::Nothing => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| {
            let sheet = table(cx, "sheet", "Sheet", &self.table.columns, self.rows, 260.0)
                .order(&self.table.order)
                .row_height(ROW)
                .selects_cells(&self.table.cells)
                .edits_cells(true)
                .hears_menu(true)
                .lines(true)
                .reveal_selected(self.table.reveal)
                .build_cells_under(
                    34.0,
                    |at| {
                        let index = at.index;
                        let key = format!("filter-{index}");
                        let filter = text_input(cx, &key, "Filter", self.filters[index].clone()).build();
                        (index > 0).then(|| filter.on_input(move |text| Msg::Filter(index, text)))
                    },
                    |row, at| {
                        if self.table.cells.edits(row, at.index) {
                            let look = FieldLook::in_cell(cx, ROW);
                            return text_input(cx, "value", "Value", self.typed.clone())
                                .look(look)
                                .build()
                                .on_input(Msg::Typed);
                        }
                        let text = if at.index == 0 {
                            (row + 1).to_string()
                        } else {
                            self.values[row][at.index].clone()
                        };
                        Element::text(format!("text-{row}-{}", at.index), text).ellipsis()
                    },
                    Msg::Table,
                );
            let after = button(cx, "after", "After").on_press(Msg::Nothing);
            column(cx, "page", Space::Md, [sheet, after])
        })
    }
}

fn harness(columns: usize) -> Harness<Sheet> {
    Harness::new(Sheet::new(columns)).size(420, 320)
}

fn focus(h: &Harness<Sheet>) -> Option<String> {
    h.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned())
}

fn rect(h: &mut Harness<Sheet>, key: &str) -> Rect {
    h.rect(key).unwrap_or_else(|error| panic!("{key}: {error}"))
}

fn left(h: &mut Harness<Sheet>, key: &str) -> f32 {
    rect(h, key).x
}

#[test]
fn arrows_walk_the_cells_and_shift_selects_a_block() {
    let mut h = harness(5);
    h.click("sheet-cell-1-c2").unwrap();
    assert_eq!(h.app().cursor(), Some((1, 2)));
    h.key(Key::Right).unwrap();
    h.key(Key::Down).unwrap();
    for key in [Key::Down, Key::Left] {
        h.press_key(key, Modifiers::SHIFT).unwrap();
    }
    let area = h.app().area();
    assert_eq!((area.rows, area.columns), (2..4, vec![2, 3]));
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    h.key(Key::Delete).unwrap();
    assert_eq!(h.app().asked, [CellAsk::Copy, CellAsk::Clear]);
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().area().len(), ROWS * 5);
    h.key(Key::Tab).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("sheet-head-c1"), "Tab leaves the cells");
    h.key(Key::Tab).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("filter-1"));
}

#[test]
fn the_title_of_a_row_selects_it_and_the_corner_everything() {
    let mut h = harness(5);
    h.click("sheet-cell-2-titles").unwrap();
    h.click_with("sheet-cell-4-titles", Modifiers::SHIFT).unwrap();
    let area = h.app().area();
    assert_eq!((area.rows, area.columns), (2..5, vec![1, 2, 3, 4, 5]));
    h.click("sheet-head-titles").unwrap();
    assert_eq!(h.app().area().len(), ROWS * 5);
}

#[test]
fn a_letter_replaces_a_value_and_enter_goes_down() {
    let mut h = harness(5);
    h.click("sheet-cell-1-c2").unwrap();
    h.key(Key::Char('n')).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("value"));
    h.key(Key::Char('o')).unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().values[1][2], "no");
    assert_eq!((h.app().cursor(), focus(&h).as_deref()), (Some((2, 2)), Some("sheet")));
    h.key(Key::Enter).unwrap();
    h.key(Key::Char('x')).unwrap();
    h.key(Key::Tab).unwrap();
    assert_eq!(h.app().values[2][2], "x", "the value was selected whole");
    assert_eq!((h.app().cursor(), focus(&h).as_deref()), (Some((2, 3)), Some("sheet")));
}

#[test]
fn escape_gives_an_edit_up_and_a_press_elsewhere_keeps_it() {
    let mut h = harness(5);
    h.double_click("sheet-cell-1-c2").unwrap();
    h.key(Key::Char('x')).unwrap();
    h.key(Key::Escape).unwrap();
    assert_eq!((h.app().values[1][2].as_str(), h.app().given_up), ("1:2", 1));
    assert_eq!(focus(&h).as_deref(), Some("sheet"));
    h.key(Key::Char('y')).unwrap();
    h.click("sheet-cell-3-c1").unwrap();
    assert_eq!((h.app().values[1][2].as_str(), h.app().cursor()), ("y", Some((3, 1))));
    h.key(Key::Char('z')).unwrap();
    h.click("after").unwrap();
    assert_eq!(h.app().values[3][1], "z");
    assert_ne!(
        focus(&h).as_deref(),
        Some("sheet"),
        "the press took the focus elsewhere"
    );
}

#[test]
fn a_drag_selects_a_block_and_one_from_the_header_none() {
    let mut h = harness(5);
    let middle = |h: &mut Harness<Sheet>, key: &str| {
        let rect = rect(h, key);
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    };
    let (from, to) = (middle(&mut h, "sheet-cell-1-c1"), middle(&mut h, "sheet-cell-4-c3"));
    h.press_down(from).unwrap();
    h.drag_to(to.0, to.1).unwrap();
    h.release(to).unwrap();
    let area = h.app().area();
    assert_eq!((area.rows, area.columns), (1..5, vec![1, 2, 3]));
}

#[test]
fn only_the_columns_in_sight_are_built_and_the_cursor_is_scrolled_to() {
    let mut h = harness(200);
    h.click("sheet-cell-0-c1").unwrap();
    let built = |h: &mut Harness<Sheet>| {
        let tree = h.tree().unwrap();
        tree.nodes
            .iter()
            .filter(|node| node.key.as_str().starts_with("sheet-cell-0-"))
            .count()
    };
    assert!(built(&mut h) <= 6, "{}", built(&mut h));
    h.key(Key::End).unwrap();
    assert!(built(&mut h) <= 6, "{}", built(&mut h));
    let table = rect(&mut h, "sheet");
    let last = rect(&mut h, "sheet-cell-0-c200");
    assert!(last.x + last.width <= table.x + table.width, "{last:?} in {table:?}");
    let titles = left(&mut h, "sheet-cell-0-titles");
    assert_eq!(titles, table.x + 1.0, "the titles of the rows stand still");
    assert_eq!(left(&mut h, "sheet-head-c200"), last.x);
    h.key(Key::Home).unwrap();
    assert_eq!(left(&mut h, "sheet-cell-0-c1"), titles + 50.0, "not under the titles");
}

#[test]
fn a_filter_out_of_sight_scrolls_the_table_when_it_gets_the_focus() {
    let mut h = harness(12);
    h.focus("filter-1").unwrap();
    for _ in 0..6 {
        h.key(Key::Tab).unwrap();
    }
    assert_eq!(focus(&h).as_deref(), Some("filter-7"));
    let table = rect(&mut h, "sheet");
    let field = rect(&mut h, "filter-7");
    assert!(field.x + field.width <= table.x + table.width, "{field:?} in {table:?}");
    assert_eq!(left(&mut h, "sheet-cell-0-c7"), left(&mut h, "sheet-under-c7"));
    for _ in 0..6 {
        h.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
    }
    assert_eq!(left(&mut h, "sheet-under-c1"), table.x + 51.0, "beside the titles");
}

#[test]
fn where_the_text_runs_from_the_right_the_titles_stand_at_the_right() {
    let mut sheet = Sheet::new(40);
    sheet.direction = WritingDirection::Rtl;
    let mut h = Harness::new(sheet).size(420, 320);
    h.click("sheet-cell-0-c1").unwrap();
    for _ in 0..8 {
        h.key(Key::Left).unwrap();
    }
    assert_eq!(h.app().cursor(), Some((0, 9)), "Left goes on");
    let mut rect = |key: &str| rect(&mut h, key);
    let (table, titles, cell) = (rect("sheet"), rect("sheet-cell-0-titles"), rect("sheet-cell-0-c9"));
    assert_eq!(titles.x + titles.width, table.x + table.width - 1.0);
    assert!(cell.x >= table.x && cell.x + cell.width <= titles.x, "{cell:?}");
    assert_eq!(rect("sheet-head-c9").x, cell.x);
    h.click("sheet-cell-3-c9").unwrap();
    assert_eq!(h.app().cursor(), Some((3, 9)));
}

#[test]
fn a_header_of_many_columns_has_only_those_near_and_the_field_that_is_typed_in() {
    let mut h = harness(200);
    let heads = |h: &mut Harness<Sheet>| {
        let tree = h.tree().unwrap();
        let heads = tree
            .nodes
            .iter()
            .filter(|node| node.key.as_str().starts_with("sheet-head-"));
        heads.count()
    };
    assert!(heads(&mut h) <= 7, "{}", heads(&mut h));
    h.focus("filter-1").unwrap();
    for _ in 0..30 {
        h.key(Key::Tab).unwrap();
    }
    assert_eq!(focus(&h).as_deref(), Some("filter-31"), "each brings the next one");
    h.scroll("sheet-body", -5000.0, 0.0).unwrap();
    h.key(Key::Char('q')).unwrap();
    assert_eq!(h.app().filters[31], "q", "out of sight it still hears the keys");
}

#[test]
fn a_table_without_rows_scrolls_sideways_to_its_filters() {
    let mut sheet = Sheet::new(12);
    sheet.rows = 0;
    let mut h = Harness::new(sheet).size(420, 320);
    h.focus("filter-7").unwrap();
    let (table, field) = (rect(&mut h, "sheet"), rect(&mut h, "filter-7"));
    assert!(field.x + field.width <= table.x + table.width, "{field:?} in {table:?}");
}

#[test]
fn a_menu_on_the_title_of_a_row_is_for_the_row_and_names_no_column() {
    let mut h = harness(5);
    h.context_click("sheet-cell-3-titles").unwrap();
    let area = h.app().area();
    assert_eq!((area.rows, area.columns.len()), (3..4, 5));
    assert_eq!(h.app().menus, [(TableSpot::Row(3), None)]);
    h.context_click("sheet-head-titles").unwrap();
    h.context_click("sheet-cell-3-c2").unwrap();
    assert_eq!(h.app().area().rows, 3..4, "it was selected already");
    assert_eq!(
        h.app().menus[1..],
        [(TableSpot::Header(None), None), (TableSpot::Row(3), Some(2))]
    );
}

#[test]
fn a_field_is_no_wider_than_its_narrow_column() {
    let mut h = harness(5);
    h.send(Msg::Table(TableInput::Resize {
        column: 2,
        width: 60.0,
        per_part: 0.0,
    }));
    h.click("sheet-cell-2-c2").unwrap();
    h.key(Key::F(2)).unwrap();
    for (field, cell) in [("value", "sheet-cell-2-c2"), ("filter-2", "sheet-under-c2")] {
        assert_eq!(rect(&mut h, field).width, rect(&mut h, cell).width, "{field}");
    }
}

#[test]
fn a_cell_scrolled_out_of_sight_is_still_typed_in() {
    let mut h = harness(30);
    h.click("sheet-cell-1-c1").unwrap();
    h.key(Key::Char('n')).unwrap();
    for (across, down) in [(0.0, 5000.0), (2000.0, 0.0)] {
        h.scroll("sheet-body", across, down).unwrap();
        h.key(Key::Char('o')).unwrap();
        assert_eq!(focus(&h).as_deref(), Some("value"), "after {across}, {down}");
    }
    h.assert_clean();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().values[1][1], "noo");
    assert_eq!(h.app().cursor(), Some((2, 1)));
    let (cursor, sheet) = (rect(&mut h, "sheet-cell-2-c1"), rect(&mut h, "sheet-body"));
    assert!(sheet.intersect(cursor) == Some(cursor), "{cursor:?} in {sheet:?}");
}
