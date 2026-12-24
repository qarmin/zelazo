//! Right clicks and context menus through the harness.

use zelazo_app::{App, Element, Key, Modifiers, PointerPress, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, NodeKey, Size};
use zelazo_test::{Harness, KeyOutcome, Selector};
use zelazo_widgets::{MenuItem, button, context_menu};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open(f32, f32),
    Pick(usize),
    Close,
    Other,
}

#[derive(Default)]
struct Board {
    menu: Option<(f32, f32)>,
    picked: Vec<usize>,
    nothing_to_paste: bool,
    grouped: bool,
}

impl App for Board {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open(x, y) => self.menu = Some((x, y)),
            Msg::Pick(index) => {
                self.picked.push(index);
                self.menu = None;
            }
            Msg::Close => self.menu = None,
            Msg::Other => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut board = Element::container("board")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(300.0),
                    height: Dimension::Px(200.0),
                },
                ..LayoutStyle::default()
            })
            .on_context_menu(|press: PointerPress| Msg::Open(press.x, press.y))
            .child(button(cx, "inside", "A button on the board").on_press(Msg::Other));
        if let Some(at) = self.menu {
            let items = [
                MenuItem::new("Cut"),
                MenuItem::new("Copy"),
                MenuItem {
                    divided: self.grouped,
                    ..MenuItem::new("Paste").disabled(self.nothing_to_paste)
                },
            ];
            board = board.child(context_menu(cx, "menu", at, items, Msg::Pick, Msg::Close));
        }
        Element::container("root").child(board)
    }
}

#[test]
fn a_right_click_opens_the_menu_where_it_was_and_a_pick_or_a_press_outside_closes_it() {
    let mut h = Harness::new(Board::default()).size(400, 300);
    let board = h.rect("board").unwrap();
    h.context_click(Selector::Point(board.x + 120.0, board.y + 150.0))
        .unwrap();
    assert_eq!(h.app().menu, Some((120.0, 150.0)));
    let menu = h.rect("menu").unwrap();
    assert_eq!(
        (menu.x, menu.y),
        (board.x + 120.0, board.y + 150.0),
        "opens at the click"
    );
    let copy = h.rect("menu-item-1").unwrap();
    h.click(Selector::Point(copy.x + 10.0, copy.y + 5.0)).unwrap();
    assert_eq!((h.app().picked.clone(), h.app().menu), (vec![1], None));

    let inside = h.rect("inside").unwrap();
    h.context_click(Selector::Point(inside.x + 5.0, inside.y + 5.0))
        .unwrap();
    assert!(
        h.app().menu.is_some(),
        "a right click on a child reaches the board's menu"
    );
    h.click("inside").unwrap();
    assert_eq!(h.app().menu, None, "a press outside closes it");
    assert_eq!(
        h.context_click(Selector::Point(390.0, 290.0)).unwrap(),
        None,
        "nothing there wants a menu"
    );
    h.assert_clean();
}

#[test]
fn the_item_under_the_pointer_is_hovered_and_escape_closes_the_menu() {
    let mut h = Harness::new(Board::default()).size(400, 300);
    h.context_click(Selector::Point(40.0, 30.0)).unwrap();
    let paste = h.rect("menu-item-2").unwrap();
    h.hover(Selector::Point(paste.x + 10.0, paste.y + 5.0)).unwrap();
    assert_eq!(
        h.runtime().ui().hover.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("menu-item-2")
    );
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert_eq!(h.app().menu, None, "Escape closes it");
    h.assert_clean();
}

#[test]
fn the_keyboard_moves_among_the_items_and_picks_one() {
    let mut h = Harness::new(Board::default()).size(400, 300);
    h.context_click(Selector::Point(40.0, 30.0)).unwrap();
    h.focus("menu-item-0").unwrap();
    assert_eq!(
        h.press_key(Key::Down, Modifiers::NONE).unwrap(),
        KeyOutcome::FocusMoved(NodeKey::new("menu-item-1"))
    );
    assert!(h.app().picked.is_empty(), "moving does not pick");
    assert_eq!(
        h.press_key(Key::Enter, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Pick(1))
    );
    assert_eq!((h.app().picked.clone(), h.app().menu), (vec![1], None));
    h.context_click(Selector::Point(40.0, 30.0)).unwrap();
    h.focus("menu-item-2").unwrap();
    assert_eq!(
        h.press_key(Key::Escape, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Close),
        "Escape on an item goes up to the menu"
    );
}

#[test]
fn only_the_items_are_tab_stops() {
    let mut h = Harness::new(Board::default()).size(400, 300);
    h.context_click(Selector::Point(40.0, 30.0)).unwrap();
    let mut seen = Vec::new();
    for _ in 0..5 {
        h.press_key(Key::Tab, Modifiers::NONE).unwrap();
        seen.extend(h.runtime().ui().focus.clone());
    }
    let seen: Vec<&str> = seen.iter().map(NodeKey::as_str).collect();
    assert!(!seen.contains(&"menu"), "{seen:?}");
    assert!(
        seen.contains(&"menu-item-0") && seen.contains(&"menu-item-2"),
        "{seen:?}"
    );
}

#[test]
fn a_disabled_item_takes_no_press_and_the_keys_pass_over_it() {
    let mut h = Harness::new(Board {
        nothing_to_paste: true,
        ..Board::default()
    })
    .size(400, 300);
    h.context_click(Selector::Point(40.0, 30.0)).unwrap();
    assert!(!h.is_enabled("menu-item-2").unwrap());
    let paste = h.rect("menu-item-2").unwrap();
    h.click(Selector::Point(paste.x + 10.0, paste.y + 5.0)).unwrap_err();
    assert!(h.app().picked.is_empty(), "nothing picked");
    h.focus("menu-item-1").unwrap();
    assert_eq!(h.press_key(Key::Down, Modifiers::NONE).unwrap(), KeyOutcome::Ignored);
    assert_eq!(
        h.press_key(Key::End, Modifiers::NONE).unwrap(),
        KeyOutcome::Ignored,
        "the last item that can be picked is the focused one"
    );
    h.assert_clean();
}

#[test]
fn a_menu_opened_near_the_corner_of_the_window_stays_inside_it() {
    let mut h = Harness::new(Board::default()).size(320, 220);
    h.context_click(Selector::Point(290.0, 190.0)).unwrap();
    let menu = h.rect("menu").unwrap();
    assert!(
        menu.x >= 0.0 && menu.y >= 0.0 && menu.right() <= 320.0 && menu.bottom() <= 220.0,
        "{menu:?}"
    );
    h.assert_clean();
}

#[test]
fn a_line_divides_the_groups_and_the_keys_cross_it() {
    let mut h = Harness::new(Board {
        grouped: true,
        ..Board::default()
    })
    .size(400, 300);
    h.context_click(Selector::Point(40.0, 30.0)).unwrap();
    let tree = h.tree().unwrap();
    let line = tree.nodes.iter().find(|n| n.key.as_str() == "menu-divider-2").unwrap();
    assert_eq!(line.role, zelazo_ir::Role::Separator);
    let (copy, paste) = (h.rect("menu-item-1").unwrap(), h.rect("menu-item-2").unwrap());
    assert!(paste.y > copy.bottom() + 4.0, "room for the line: {copy:?} {paste:?}");
    h.focus("menu-item-1").unwrap();
    assert_eq!(
        h.press_key(Key::Down, Modifiers::NONE).unwrap(),
        KeyOutcome::FocusMoved(NodeKey::new("menu-item-2"))
    );
    h.assert_clean();
}

#[test]
fn a_menu_is_as_wide_as_its_longest_item() {
    struct Long;
    impl App for Long {
        type Msg = usize;

        fn update(&mut self, _: usize) -> Task<usize> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<usize> {
            let items = [
                MenuItem::new("Cut"),
                MenuItem::new("Paste without the formatting of the source").shortcut("Ctrl+Shift+V"),
            ];
            Element::container("root").child(context_menu(cx, "menu", (10.0, 10.0), items, |index| index, 9))
        }
    }
    let mut h = Harness::new(Long).size(600, 300);
    let (menu, item) = (h.rect("menu").unwrap(), h.rect("menu-item-1").unwrap());
    let keys = h.rect("menu-item-1-shortcut").unwrap();
    assert!(menu.width > 180.0, "{menu:?}");
    assert!(
        keys.right() <= item.right(),
        "the keys inside the item: {keys:?} {item:?}"
    );
    h.assert_clean();
}

#[test]
fn the_pointer_over_the_padding_of_a_menu_lights_nothing_only_its_items_light() {
    let mut h = Harness::new(Board::default()).size(400, 300);
    let board = h.rect("board").unwrap();
    h.context_click(Selector::Point(board.x + 120.0, board.y + 150.0))
        .unwrap();
    h.settle();
    let menu = h.rect("menu").unwrap();
    h.hover(Selector::Point(menu.x + 150.0, menu.y + 150.0)).unwrap();
    h.settle();
    h.assert_no_visual_change(|h| {
        h.hover(Selector::Point(menu.x + 1.5, menu.y + 1.5)).unwrap();
        h.settle();
    });
}

#[test]
fn down_goes_into_a_menu_opened_by_the_pointer_and_closing_it_gives_the_focus_back() {
    let focus = |h: &Harness<Board>| h.runtime().ui().focus.as_ref().map(ToString::to_string);
    for (into, item) in [(Key::Down, "menu-item-0"), (Key::Up, "menu-item-2")] {
        let mut h = Harness::new(Board::default()).size(400, 300);
        h.context_click(Selector::Point(40.0, 30.0)).unwrap();
        h.key(into).unwrap();
        assert_eq!(focus(&h).as_deref(), Some(item));
        h.key(Key::Escape).unwrap();
        assert_eq!(focus(&h), None, "nothing had it before");
    }
}
