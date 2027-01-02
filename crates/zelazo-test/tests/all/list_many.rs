//! A list and a grid of which any number of items can be selected: presses, keys and the rubber band.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_behavior::SelectStep;
use zelazo_ir::{Extent, Role, WritingDirection};
use zelazo_test::{Explore, Harness, Selector};
use zelazo_widgets::{
    ListInput, ListMenu, ListOutcome, ListState, RowHeights, button, column, label, virtual_grid, virtual_list,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    /// 24 high each.
    Rows,
    /// 20 and 40 high in turn.
    Heights,
    /// Rows named by the item they show, from the last to the first.
    Keyed,
    /// Four cells a row, 75 by 50.
    Grid,
    /// Three cells a row, 90 by 50, with 28 left beside them.
    FixedGrid,
}

#[derive(Clone, Debug)]
enum Msg {
    List(ListInput),
    Button(usize),
}

struct Page {
    direction: WritingDirection,
    shown: Shown,
    count: usize,
    list: ListState,
    opened: Option<usize>,
    pressed: Option<usize>,
    menu: Option<ListMenu>,
}

const HEIGHT: f32 = 242.0;

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::List(input) => match self.list.apply(input) {
                ListOutcome::Activated(index) => self.opened = Some(index),
                ListOutcome::Menu(menu) => self.menu = Some(menu),
                ListOutcome::Changed
                | ListOutcome::Moved(_)
                | ListOutcome::Dropped { .. }
                | ListOutcome::DroppedOn(_) => {}
            },
            Msg::Button(index) => self.pressed = Some(index),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| self.items(cx))
    }
}

impl Page {
    fn items(&self, cx: &ViewCx) -> Element<Msg> {
        let list = virtual_list(cx, "items", "Items", self.count, 24.0)
            .height(HEIGHT)
            .rubber_band()
            .hears_menu(true);
        let grid = |width| {
            virtual_grid(cx, "items", "Items", self.count, width, 50.0)
                .height(HEIGHT)
                .rubber_band()
                .hears_menu(true)
        };
        let text = |index: usize| label(&format!("text-{index}"), format!("Item {index}"));
        let items = match self.shown {
            Shown::Rows => list.build_many(
                &self.list,
                |index| {
                    if index == 3 {
                        button(cx, "inside", "Press").on_press(Msg::Button(index))
                    } else {
                        text(index)
                    }
                },
                Msg::List,
            ),
            Shown::Heights => {
                let heights = RowHeights::new((0..self.count).map(|row| if row % 2 == 0 { 20.0 } else { 40.0 }));
                list.row_heights(&heights).build_many(&self.list, text, Msg::List)
            }
            Shown::Keyed => list.build_keyed_many(&self.list, |index| self.count - index, text, Msg::List),
            Shown::Grid => grid(70.0).build_many(&self.list, text, Msg::List),
            Shown::FixedGrid => grid(90.0).fixed_width().build_many(&self.list, text, Msg::List),
        };
        column(cx, "page", Space::Md, [items])
    }
}

const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::CTRL
};

fn harness(shown: Shown, count: usize) -> Harness<Page> {
    harness_from(shown, count, WritingDirection::Ltr)
}

fn harness_from(shown: Shown, count: usize, direction: WritingDirection) -> Harness<Page> {
    let page = Page {
        direction,
        shown,
        count,
        list: ListState::default(),
        opened: None,
        pressed: None,
        menu: None,
    };
    let mut h = Harness::new(page).size(302, 320);
    h.settle();
    h
}

fn chosen(h: &Harness<Page>) -> Vec<usize> {
    h.app().list.chosen.rows().collect()
}

fn scrolled(h: &Harness<Page>) -> f64 {
    h.runtime().ui().scroll.get(&"items".into()).map_or(0.0, |at| at.y)
}

/// Drags from one point to another, both from the inside of the list's border, and leaves the button down.
fn drag(h: &mut Harness<Page>, from: (f32, f32), to: (f32, f32), modifiers: Modifiers) {
    h.press_at(Selector::Point(from.0 + 1.0, from.1 + 1.0), modifiers, 1)
        .expect("the list is there");
    h.drag_to(to.0 + 1.0, to.1 + 1.0).expect("a drag");
}

#[test]
fn presses_and_keys_select_rows_as_in_a_table() {
    for (shown, first) in [
        (Shown::Rows, "items-row-0"),
        (Shown::Heights, "items-row-0"),
        (Shown::Keyed, "items-row-1000"),
    ] {
        let mut h = harness(shown, 1000);
        h.click(first).unwrap();
        h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
        h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
        assert_eq!(chosen(&h), [0, 1, 2], "{shown:?}");
        h.click_with(first, Modifiers::CTRL).unwrap();
        assert_eq!(chosen(&h), [1, 2]);
        h.press_key(Key::End, Modifiers::CTRL).unwrap();
        h.press_key(Key::Space, Modifiers::CTRL).unwrap();
        assert_eq!(chosen(&h), [1, 2, 999]);
        assert!(scrolled(&h) > 20_000.0, "the cursor is scrolled into view");
        let tree = h.tree().unwrap();
        let last = tree.nodes.iter().find(|node| node.state.current).unwrap();
        assert_eq!((last.role, last.state.selected), (Role::ListItem, true));
        assert_eq!(last.state.extent.as_deref(), Some(&Extent::Item(999)));
        let list = tree.nodes.iter().find(|node| node.role == Role::List).unwrap();
        assert_eq!(
            list.state.extent.as_deref(),
            Some(&Extent::Items {
                count: 1000,
                many: true
            })
        );
        assert!(last.rect.bottom() <= list.rect.bottom());
        h.press_key(Key::Enter, Modifiers::NONE).unwrap();
        assert_eq!(h.app().opened, Some(999));
        h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
        assert_eq!(h.app().list.chosen.len(), 1000);
        h.press_key(Key::Char('a'), CTRL_SHIFT).unwrap();
        assert!(chosen(&h).is_empty());
        h.press_key(Key::PageUp, Modifiers::NONE).unwrap();
        let page = 999 - chosen(&h)[0];
        assert!((6..=10).contains(&page), "{shown:?}: {page} rows a page");
        h.assert_clean();
    }
}

#[test]
fn a_control_in_a_row_keeps_its_press_and_a_double_click_opens_a_row() {
    let mut h = harness(Shown::Rows, 1000);
    h.click("inside").unwrap();
    assert_eq!((h.app().pressed, chosen(&h)), (Some(3), vec![]));
    h.double_click("items-row-5").unwrap();
    assert_eq!((h.app().opened, chosen(&h)), (Some(5), vec![5]));
}

#[test]
fn the_arrows_go_by_cell_and_by_row_of_a_grid_and_grow_a_range() {
    let mut h = harness(Shown::Grid, 1001);
    h.click("items-cell-5").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), [9]);
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    h.press_key(Key::Up, Modifiers::SHIFT).unwrap();
    assert_eq!(chosen(&h), [4, 5, 6, 7, 8, 9]);
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), [1000]);
    let (cell, grid) = (h.rect("items-cell-1000").unwrap(), h.rect("items").unwrap());
    assert!(cell.bottom() <= grid.bottom(), "{cell:?} in {grid:?}");
    h.press_key(Key::PageUp, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), [984], "four rows of 50 fit in 240");
    h.assert_clean();

    let mut h = harness_from(Shown::Grid, 1001, WritingDirection::Rtl);
    h.click("items-cell-5").unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), [6], "from the right, Left goes on");
    drag(&mut h, (30.0, 10.0), (40.0, 60.0), Modifiers::NONE);
    assert_eq!(chosen(&h), [3, 7], "the last cells of the rows are at the left");
}

#[test]
fn a_band_selects_the_cells_it_touches_and_gives_up_what_it_left() {
    let mut h = harness(Shown::Grid, 1001);
    drag(&mut h, (80.0, 10.0), (170.0, 60.0), Modifiers::NONE);
    assert_eq!(chosen(&h), [1, 2, 5, 6]);
    h.drag_to(171.0, 41.0).unwrap();
    assert_eq!(chosen(&h), [1, 2], "the second row was left");
    let drawn = h.rect("items-band").unwrap();
    assert_eq!((drawn.x, drawn.y, drawn.width, drawn.height), (81.0, 11.0, 90.0, 30.0));
    h.release((171.0, 41.0)).unwrap();
    h.rect("items-band").unwrap_err();
    assert_eq!(chosen(&h), [1, 2]);

    drag(&mut h, (10.0, 110.0), (20.0, 120.0), Modifiers::CTRL);
    assert_eq!(chosen(&h), [1, 2, 8], "Ctrl adds");
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert!(h.rect("items-band").is_err(), "given up");
    h.release((21.0, 121.0)).unwrap();
    h.assert_clean();
}

#[test]
fn a_band_held_at_the_edge_scrolls_the_grid_and_keeps_its_start() {
    let mut h = harness(Shown::Grid, 1001);
    drag(&mut h, (10.0, 60.0), (20.0, HEIGHT + 30.0), Modifiers::NONE);
    h.advance(1000);
    h.settle();
    let at = scrolled(&h);
    assert!(at > 100.0, "{at}");
    let rows = ((at + f64::from(HEIGHT) + 30.0) / 50.0).ceil() as usize;
    assert_eq!(chosen(&h), (1..rows).map(|row| row * 4).collect::<Vec<_>>());
    h.release((21.0, HEIGHT + 31.0)).unwrap();
    h.assert_clean();
}

#[test]
fn a_band_beside_or_below_the_items_selects_none_and_makes_nothing_longer() {
    let mut h = harness(Shown::FixedGrid, 7);
    h.click("items-cell-1").unwrap();
    drag(&mut h, (280.0, 10.0), (290.0, 220.0), Modifiers::NONE);
    assert!(chosen(&h).is_empty(), "in what the cells leave of the row");
    h.drag_to(241.0, HEIGHT + 60.0).unwrap();
    assert_eq!(chosen(&h), [2, 5]);
    h.advance(500);
    h.settle();
    assert_eq!(scrolled(&h), 0.0);
    let band = h.rect("items-band").unwrap();
    assert!(band.bottom() <= HEIGHT, "{band:?}");
    h.release((241.0, HEIGHT + 60.0)).unwrap();
    h.click_with(Selector::Point(150.0, 200.0), Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), [2, 5]);
    h.click(Selector::Point(150.0, 200.0)).unwrap();
    assert!(chosen(&h).is_empty(), "a press beside the items");
    h.assert_clean();
}

#[test]
fn a_band_over_rows_of_different_heights_and_far_down_a_list() {
    let mut h = harness(Shown::Heights, 1000);
    drag(&mut h, (10.0, 25.0), (200.0, 61.0), Modifiers::NONE);
    assert_eq!(chosen(&h), [1, 2]);
    h.release((201.0, 62.0)).unwrap();

    let mut h = harness(Shown::Rows, 10_000_000);
    h.scroll_at(50.0, 50.0, 0.0, 9_000_000.0 * 24.0).unwrap();
    h.settle();
    drag(&mut h, (10.0, 20.0), (200.0, 70.0), Modifiers::NONE);
    assert_eq!(chosen(&h), [9_000_000, 9_000_001, 9_000_002]);
    let drawn = h.rect("items-band").unwrap();
    assert_eq!((drawn.y, drawn.height), (21.0, 50.0), "to the pixel, 216 million down");
    h.release((201.0, 71.0)).unwrap();
    h.assert_clean();
}

#[test]
fn the_selection_follows_the_items_to_their_new_places() {
    let mut list = ListState::default();
    list.apply(ListInput::Choose(SelectStep::Only(1)));
    list.apply(ListInput::Choose(SelectStep::Toggle(4)));
    list.items_moved(|index| index.checked_sub(2));
    assert_eq!(list.chosen.ranges(), [std::ops::Range { start: 2, end: 3 }]);
    assert_eq!(list.chosen.cursor(), Some(2));
}

#[test]
fn a_finger_scrolls_a_list_with_a_band_and_draws_one_where_nothing_scrolls() {
    let point = |x: f32, y: f32| Selector::Point(x, y);
    for shown in [Shown::Rows, Shown::Grid] {
        let mut h = harness(shown, 1000).drag_scrolls(true);
        h.flick(point(100.0, 200.0), point(110.0, 50.0), 200).unwrap();
        h.settle();
        assert!(scrolled(&h) >= 140.0, "{shown:?}: {}", scrolled(&h));
        assert!(chosen(&h).is_empty(), "{shown:?}");
        h.advance(2000);
        h.flick(point(100.0, 200.0), point(20.0, 200.0), 200).unwrap();
        h.settle();
        assert!(chosen(&h).is_empty(), "{shown:?}: nothing scrolls that way");
        h.advance(2000);
        h.click(point(100.0, 100.0)).unwrap();
        assert_eq!(chosen(&h).len(), 1, "{shown:?}: a tap");
        h.assert_clean();
    }
    let mut h = harness(Shown::Rows, 5).drag_scrolls(true);
    drag(&mut h, (10.0, 10.0), (100.0, 60.0), Modifiers::NONE);
    assert_eq!(chosen(&h), [0, 1, 2]);
}

#[test]
fn a_menu_selects_the_item_it_is_on_and_keeps_a_selection_it_is_in() {
    for shown in [Shown::Rows, Shown::Heights, Shown::Grid] {
        let mut h = harness(shown, 20);
        let item = |h: &Harness<Page>| h.app().menu.and_then(|menu| menu.item);
        h.context_click("text-2").unwrap();
        assert_eq!((item(&h), chosen(&h)), (Some(2), vec![2]), "{shown:?}");
        h.click_with("text-4", Modifiers::SHIFT).unwrap();
        h.context_click("text-4").unwrap();
        assert_eq!((item(&h), chosen(&h)), (Some(4), vec![2, 3, 4]), "{shown:?}");
        let (menu, at) = (h.app().menu.expect("a menu"), h.rect("text-4").unwrap());
        assert!(
            menu.y >= at.y && menu.y <= at.bottom(),
            "{shown:?}: {menu:?} not on {at:?}"
        );
        h.click("text-1").unwrap();
        h.press_key(Key::ContextMenu, Modifiers::NONE).unwrap();
        assert_eq!(item(&h), Some(1), "{shown:?}: the key asks for the selected one");
        assert!(h.app().opened.is_none());
        h.assert_clean();
    }
    let mut h = harness(Shown::Rows, 2);
    h.click("text-0").unwrap();
    h.context_click(Selector::Point(100.0, 200.0)).unwrap();
    assert_eq!((h.app().menu.map(|menu| menu.item), chosen(&h)), (Some(None), vec![0]));
}

#[test]
fn random_input_finds_no_problem() {
    for shown in [Shown::Rows, Shown::Heights, Shown::Grid, Shown::FixedGrid] {
        let report = harness(shown, 200).explore(&Explore::new(1).steps(120)).unwrap();
        assert!(report.passed(), "{shown:?}: {}", report.summary());
        assert_eq!(harness(shown, 200).monkey(2, 150), Ok(()), "{shown:?}");
    }
}
