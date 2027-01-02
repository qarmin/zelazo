//! Titles of a list that stay at its top while the rows of their group go by.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ListInput, ListState, RowHeights, StickyRows, button, column, label, link, virtual_list};

const ROWS: usize = 1_000_000;
/// A title and the rows of its group.
const GROUP: usize = 10;
const ROW: f32 = 20.0;
const HEIGHT: f32 = 202.0;
const BORDER: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Plain,
    Keyed,
    Heights,
    Measured,
    Many,
}

const KINDS: [Kind; 5] = [Kind::Plain, Kind::Keyed, Kind::Heights, Kind::Measured, Kind::Many];

#[derive(Clone, Debug)]
enum Msg {
    Title(usize),
    Link,
    List(ListInput),
}

struct Groups {
    kind: Kind,
    count: usize,
    titles: StickyRows,
    pressed: Vec<usize>,
    list: ListState,
}

impl App for Groups {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Title(index) => self.pressed.push(index),
            Msg::Link => {}
            Msg::List(input) => drop(self.list.apply(input)),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = virtual_list(cx, "list", "List", self.count, ROW)
            .height(HEIGHT)
            .sticky_rows(&self.titles);
        let row = |index: usize| {
            if index.is_multiple_of(GROUP) {
                button(cx, format!("title-{index}"), "T")
                    .on_press(Msg::Title(index))
                    .map_node(|mut node| {
                        node.layout.size.width = zelazo_ir::Dimension::Px(40.0);
                        node.layout.size.height = zelazo_ir::Dimension::Px(ROW);
                        node.layout.min_size.height = zelazo_ir::Dimension::Auto;
                        node
                    })
            } else if self.kind == Kind::Many {
                label(&format!("text-{index}"), format!("Row {index}"))
            } else {
                link(&format!("link-{index}"), format!("Row {index}"), Msg::Link)
            }
        };
        let list = match self.kind {
            Kind::Plain => list.build(row),
            Kind::Keyed => list.build_keyed(|index| index, row),
            Kind::Heights => list
                .row_heights(&RowHeights::new((0..self.count).map(|_| ROW)))
                .build(row),
            Kind::Measured => list.measure_rows().build(row),
            Kind::Many => list.build_many(&self.list, row, Msg::List),
        };
        column(cx, "page", Space::Md, [list])
    }
}

fn groups(kind: Kind) -> Harness<Groups> {
    titled(kind, |count| StickyRows::new((0..count).step_by(GROUP)))
}

fn titled(kind: Kind, titles: impl Fn(usize) -> StickyRows) -> Harness<Groups> {
    let count = if kind == Kind::Heights || kind == Kind::Measured {
        1000
    } else {
        ROWS
    };
    let mut h = Harness::new(Groups {
        kind,
        count,
        titles: titles(count),
        pressed: Vec::new(),
        list: ListState::default(),
    })
    .size(300, 260);
    h.settle();
    h
}

/// Where row `row` stands, from the top of what the list shows; `None` when it is not built.
fn top(h: &mut Harness<Groups>, row: usize) -> Option<f32> {
    let list = h.rect("list").expect("the list").y + BORDER;
    h.rect(format!("list-row-{row}").as_str())
        .ok()
        .map(|rect| rect.y - list)
}

/// Presses `x` and `y` units from the corner of what the list shows.
fn click(h: &mut Harness<Groups>, x: f32, y: f32) {
    h.click(Selector::at("list", x + BORDER, y + BORDER)).expect("a click");
}

#[test]
fn a_title_stays_at_the_top_until_the_next_one_pushes_it_out() {
    for kind in KINDS {
        let mut h = groups(kind);
        let row = if kind == Kind::Measured {
            h.rect("list-row-1").unwrap().height
        } else {
            ROW
        };
        assert_eq!(top(&mut h, 0), Some(0.0), "{kind:?}");
        h.scroll("list", 0.0, 50.0).unwrap();
        assert_eq!(top(&mut h, 0), Some(0.0), "{kind:?}");
        click(&mut h, 10.0, 10.0);
        assert_eq!(h.app().pressed, [0], "{kind:?}: pressed where it is seen");

        let next = ROW + 9.0 * row;
        h.scroll("list", 0.0, next - 65.0).unwrap();
        assert_eq!(top(&mut h, 10), Some(15.0), "{kind:?}");
        assert_eq!(top(&mut h, 0), Some(-5.0), "{kind:?}: pushed");
        h.scroll("list", 0.0, 15.0).unwrap();
        assert_eq!(top(&mut h, 10), Some(0.0), "{kind:?}");
        h.scroll("list", 0.0, 2.0).unwrap();
        assert_eq!(top(&mut h, 10), Some(0.0), "{kind:?}");
        h.assert_clean();
    }
}

#[test]
fn the_title_of_rows_far_from_it_is_there() {
    for kind in [Kind::Plain, Kind::Keyed, Kind::Many] {
        let mut h = groups(kind);
        h.scroll("list", 0.0, 500_007.0 * ROW + 3.0).unwrap();
        assert_eq!(top(&mut h, 500_000), Some(0.0), "{kind:?}");
        assert_eq!(top(&mut h, 500_007), Some(-3.0), "{kind:?}");
        click(&mut h, 10.0, 10.0);
        assert_eq!(h.app().pressed, [500_000], "{kind:?}");
        h.assert_clean();
    }
}

#[test]
fn a_row_the_keys_reach_comes_out_from_under_the_title() {
    let mut h = groups(Kind::Many);
    h.scroll("list", 0.0, 100.0).unwrap();
    click(&mut h, 100.0, 30.0);
    assert_eq!(h.app().list.chosen.cursor(), Some(6));
    for (row, title) in [(5, 0), (4, 0), (3, 0)] {
        h.press_key(Key::Up, Modifiers::NONE).unwrap();
        assert_eq!(h.app().list.chosen.cursor(), Some(row));
        assert!(top(&mut h, row).unwrap() >= ROW, "row {row} is seen");
        assert_eq!(top(&mut h, title), Some(0.0));
    }
    h.assert_clean();
}

#[test]
fn a_press_on_a_title_selects_it_and_not_the_row_under_it() {
    let mut h = groups(Kind::Many);
    h.scroll("list", 0.0, 100.0).unwrap();
    click(&mut h, 100.0, 10.0);
    assert_eq!(h.app().list.chosen.cursor(), Some(0));
    h.assert_clean();
}

#[test]
fn rows_before_the_first_title_go_by_without_one() {
    let mut h = titled(Kind::Plain, |_| StickyRows::new([30]));
    h.scroll("list", 0.0, 100.0).unwrap();
    assert_eq!(top(&mut h, 5), Some(0.0));
    assert_eq!(top(&mut h, 0), None);
    h.assert_clean();
}

#[test]
fn a_control_tab_goes_back_to_comes_out_from_under_the_title() {
    for kind in [Kind::Plain, Kind::Keyed, Kind::Heights] {
        let mut h = groups(kind);
        h.scroll("list", 0.0, 100.0).unwrap();
        h.focus("link-6").unwrap();
        h.scroll("list", 0.0, 20.0).unwrap();
        for row in [5, 4, 3] {
            h.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
            h.settle();
            assert_eq!(h.runtime().ui().focus, Some(format!("link-{row}").into()), "{kind:?}");
            assert_eq!(top(&mut h, row), Some(ROW), "{kind:?}: right under the title");
        }
        h.assert_clean();
    }
}

#[test]
fn a_title_the_focus_goes_to_does_not_move_the_list() {
    let mut h = groups(Kind::Plain);
    h.scroll("list", 0.0, 100.0).unwrap();
    h.focus("title-0").unwrap();
    h.settle();
    assert_eq!(top(&mut h, 5), Some(0.0));
}
