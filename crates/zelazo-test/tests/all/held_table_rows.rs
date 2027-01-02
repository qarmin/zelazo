//! `keep_rows_in_view` of a table and a tree: rows that come or go above the ones in view do not move them.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_layout::{Axis, ScrollBarLook};
use zelazo_scene::Op;
use zelazo_test::Harness;
use zelazo_widgets::{SortOrder, TableColumn, TreeRow, TreeState, table, tree_view};

const ROW: f32 = 20.0;
const HEIGHT: f32 = 250.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Table,
    Tree,
    TreeTable,
}

struct Rows {
    shown: Shown,
    ids: Vec<u32>,
    sort: Option<(usize, SortOrder)>,
    row_height: f32,
    holds: bool,
    /// The selected row and the request to show it.
    selected: Option<usize>,
    reveal: u64,
    place: &'static str,
}

#[derive(Clone, Debug)]
enum Msg {
    Ids(Vec<u32>),
    Sort(Vec<u32>, SortOrder),
    Height(f32),
    Reveal(Vec<u32>, usize),
    Place(Vec<u32>, &'static str),
    Input,
}

impl App for Rows {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Ids(ids) => self.ids = ids,
            Msg::Sort(ids, order) => (self.ids, self.sort) = (ids, Some((0, order))),
            Msg::Height(height) => self.row_height = height,
            Msg::Reveal(ids, row) => {
                self.ids = ids;
                self.selected = Some(row);
                self.reveal += 1;
            }
            Msg::Place(ids, place) => (self.ids, self.place) = (ids, place),
            Msg::Input => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let id = |row: usize| self.ids.get(row).map_or_else(String::new, |id| format!("id {id}"));
        let tree: Vec<TreeRow> = (0..self.ids.len())
            .map(|row| TreeRow {
                id: id(row),
                label: id(row),
                depth: 0,
                has_children: false,
                expanded: false,
            })
            .collect();
        let columns = [TableColumn::new("name", "Name", 150.0)];
        let shown = match self.shown {
            Shown::Tree => {
                cx.scroll_place("rows", self.place);
                let tree = tree_view(cx, "rows", "Rows", &tree)
                    .height(HEIGHT)
                    .row_height(self.row_height)
                    .selected(self.selected)
                    .reveal_selected(self.reveal);
                let tree = if self.holds { tree.keep_rows_in_view() } else { tree };
                tree.build(|_| Msg::Input)
            }
            Shown::Table | Shown::TreeTable => {
                let table = table(cx, "rows", "Rows", &columns, self.ids.len(), HEIGHT)
                    .row_height(self.row_height)
                    .sorted(self.sort)
                    .selected(self.selected)
                    .reveal_selected(self.reveal)
                    .scroll_place(self.place);
                let table = if self.holds { table.keep_rows_in_view(id) } else { table };
                let table = if self.shown == Shown::TreeTable {
                    table.tree(&tree, &TreeState::default())
                } else {
                    table
                };
                table.build(|row, _| id(row), |_| Msg::Input)
            }
        };
        Element::container("root").child(shown)
    }
}

fn open(shown: Shown) -> Harness<Rows> {
    open_with(shown, true)
}

fn open_with(shown: Shown, holds: bool) -> Harness<Rows> {
    let app = Rows {
        shown,
        ids: (100..300).collect(),
        sort: None,
        row_height: ROW,
        holds,
        selected: None,
        reveal: 0,
        place: "first",
    };
    let mut h = Harness::new(app).size(220, 300);
    h.frame().expect("the first frame");
    h
}

fn scrolled(h: &Harness<Rows>) -> NodeKey {
    scrolled_key(h.app().shown)
}

fn scrolled_key(shown: Shown) -> NodeKey {
    NodeKey::new(if shown == Shown::Tree { "rows" } else { "rows-body" })
}

fn offset(h: &mut Harness<Rows>) -> f64 {
    h.frame().expect("a frame");
    h.runtime().ui().scroll.get(&scrolled(h)).map_or(0.0, |offset| offset.y)
}

/// Where the row named `id 121` is drawn.
fn y(h: &mut Harness<Rows>) -> f32 {
    let (list, _) = h.display_list().expect("a display list");
    let mut texts = list.commands.iter().filter_map(|command| match &command.op {
        Op::Text { rect, text, .. } if text == "id 121" => Some(rect.y),
        _ => None,
    });
    texts.next_back().expect("the row is drawn")
}

const ALL: [Shown; 3] = [Shown::Table, Shown::Tree, Shown::TreeTable];

#[test]
fn rows_that_come_or_go_above_leave_the_ones_in_view_where_they_are() {
    for shown in ALL {
        let mut h = open(shown);
        let key = scrolled(&h);
        h.scroll(key, 0.0, 410.0).expect("a turn of the wheel");
        let there = y(&mut h);
        for (ids, expected) in [
            ((97..300).collect(), 470.0),
            ((110..300).collect(), 210.0),
            ((110..360).collect(), 210.0),
            ((50..360).collect(), 1410.0),
            ((50..360).filter(|id| *id != 115).collect::<Vec<u32>>(), 1390.0),
        ] {
            h.send(Msg::Ids(ids));
            assert_eq!((offset(&mut h), y(&mut h)), (expected, there), "{shown:?}");
        }
        h.assert_clean();
    }
}

#[test]
fn at_the_start_new_rows_show_and_without_the_setting_the_offset_stays() {
    for shown in ALL {
        let mut h = open(shown);
        h.send(Msg::Ids((90..300).collect()));
        assert_eq!(offset(&mut h), 0.0, "{shown:?}");
        let mut h = open_with(shown, false);
        let key = scrolled(&h);
        h.scroll(key, 0.0, 410.0).expect("a turn of the wheel");
        h.send(Msg::Ids((90..300).collect()));
        assert_eq!(offset(&mut h), 410.0, "{shown:?}");
    }
}

#[test]
fn a_table_sorted_otherwise_stays_at_its_offset() {
    let mut h = open(Shown::Table);
    h.scroll("rows-body", 0.0, 410.0).expect("a turn of the wheel");
    h.send(Msg::Sort((100..300).rev().collect(), SortOrder::Descending));
    assert_eq!(offset(&mut h), 410.0);
    h.send(Msg::Ids((100..303).rev().collect()));
    assert_eq!(offset(&mut h), 470.0, "and holds its rows in the new order");
}

#[test]
fn rows_of_another_height_go_on_with_the_same_one_first() {
    for shown in ALL {
        let mut h = open(shown);
        let key = scrolled(&h);
        h.scroll(key, 0.0, 400.0).expect("a turn of the wheel");
        assert_eq!(offset(&mut h), 400.0);
        h.send(Msg::Height(30.0));
        assert_eq!(offset(&mut h), 600.0, "{shown:?}");
        h.send(Msg::Ids((98..300).collect()));
        assert_eq!(offset(&mut h), 660.0, "{shown:?}");
        h.assert_clean();
    }
}

#[test]
fn a_row_asked_for_is_shown_from_where_the_rows_stood() {
    for shown in [Shown::Table, Shown::Tree] {
        let mut h = open(shown);
        let key = scrolled(&h);
        h.scroll(key, 0.0, 410.0).expect("a turn of the wheel");
        offset(&mut h);
        h.send(Msg::Reveal((97..300).collect(), 27));
        assert_eq!(offset(&mut h), 470.0, "{shown:?}: the row is in view");
        h.send(Msg::Reveal((97..300).collect(), 2));
        assert_eq!(offset(&mut h), 40.0, "{shown:?}");
        h.assert_clean();
    }
}

#[test]
fn another_content_opens_at_its_own_place() {
    for shown in ALL {
        let mut h = open(shown);
        let key = scrolled(&h);
        h.scroll(key, 0.0, 410.0).expect("a turn of the wheel");
        offset(&mut h);
        h.send(Msg::Place((105..300).collect(), "second"));
        assert_eq!(offset(&mut h), 0.0, "{shown:?}");
        h.send(Msg::Place((100..300).collect(), "first"));
        assert_eq!(offset(&mut h), 410.0, "{shown:?}");
    }
}

#[test]
fn a_scroll_bar_held_goes_on_from_the_rows_in_view_after_others_came() {
    for shown in ALL {
        let mut h = open(shown);
        let key = scrolled(&h);
        h.scroll(key.clone(), 0.0, 410.0).expect("a turn of the wheel");
        let rect = h.rect(key).expect("the rows");
        let look = ScrollBarLook::default();
        let x = rect.right() - 1.0 - look.margin - look.thickness / 2.0;
        let layout = h.layout().expect("a layout");
        let bars = layout.get(&scrolled_key(shown)).expect("the rows").scroll_bars(look);
        let thumb = bars.iter().find(|bar| bar.axis == Axis::Vertical).expect("a bar").thumb;
        let at = thumb.y + thumb.height / 2.0;
        h.press_down((x, at)).expect("a press on the thumb");
        let before = offset(&mut h);
        h.send(Msg::Ids((50..300).collect()));
        let came = offset(&mut h);
        assert!((came - before - 1000.0).abs() < 1.0, "{shown:?}: {before} {came}");
        h.drag_to(x, at + 0.1).expect("a small step");
        let after = offset(&mut h);
        assert!((after - came).abs() < 10.0, "{shown:?}: {came} {after}");
        h.release((x, at)).expect("a release");
        h.assert_clean();
    }
}
