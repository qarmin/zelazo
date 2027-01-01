//! Popups used more than once or in odd states: a dropdown of a dialog that was closed and opened again, one with
//! nothing in it, a submenu the keyboard closed under a pointer that rests, and the wheel over a dialog.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::Harness;
use zelazo_widgets::{
    DropdownInput, DropdownState, MenuInput, MenuItem, button, column, dialog, dropdown, label, nested_menu,
};

#[derive(Default)]
struct Page {
    asks: bool,
    options: Vec<&'static str>,
    size: DropdownState,
    menu: Option<Vec<usize>>,
    behind: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Ask(bool),
    Size(DropdownInput),
    Menu(MenuInput),
    Behind,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Ask(asks) => self.asks = asks,
            Msg::Size(input) => drop(self.size.apply(input, &self.options)),
            Msg::Menu(MenuInput::Open(path)) => self.menu = Some(path),
            Msg::Menu(_) => self.menu = None,
            Msg::Behind => self.behind += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let sizes = |cx: &ViewCx| dropdown(cx, "size", "Size", &self.options, &self.size, 160.0, Msg::Size);
        let rows = (0..40).map(|row| label(&format!("row-{row}"), format!("Row {row}")));
        let list = Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(380.0),
                    height: Dimension::Px(200.0),
                },
                shrink: 0.0,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .with_children(rows);
        let mut page = column(
            cx,
            "page",
            Space::Sm,
            [button(cx, "behind", "Behind").on_press(Msg::Behind), list],
        );
        if self.asks {
            page = page.child(dialog(
                cx,
                "ask",
                "Which size?",
                [sizes(cx), button(cx, "done", "Done").on_press(Msg::Ask(false))],
            ));
        } else {
            page = page.child(sizes(cx));
        }
        let items = [
            MenuItem::new("Copy"),
            MenuItem::new("Sort by").submenu(["Name", "Size"]),
            MenuItem::new("Delete"),
        ];
        page.with_children(
            self.menu
                .as_ref()
                .map(|open| nested_menu(cx, "menu", (20.0, 20.0), &items, open, Msg::Menu)),
        )
    }
}

fn open(page: Page) -> Harness<Page> {
    Harness::new(page).size(400, 360)
}

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

#[test]
fn a_dropdown_in_a_dialog_opened_again_still_takes_clicks() {
    let mut h = open(Page {
        options: SIZES.to_vec(),
        ..Page::default()
    });
    for (round, option) in [(0, 2), (1, 0), (2, 1)] {
        h.send(Msg::Ask(true));
        h.click("size-trigger").unwrap();
        assert!(h.app().size.open, "round {round}");
        h.click(format!("size-option-{option}").as_str()).unwrap();
        assert_eq!((h.app().size.open, h.app().size.selected), (false, Some(option)));
        // Closed with the list still open: the next dialog begins with what the application kept.
        if round == 1 {
            h.click("size-trigger").unwrap();
        }
        h.key(Key::Escape).unwrap();
        h.click("done").unwrap();
        assert!(!h.app().asks);
    }
    h.assert_clean();
}

#[test]
fn an_open_dropdown_with_nothing_in_it_swallows_no_press() {
    let mut h = open(Page::default());
    h.click("size-trigger").unwrap();
    h.click("behind").unwrap();
    assert_eq!((h.app().behind, h.app().size.open), (1, false));
    h.click("behind").unwrap();
    assert_eq!(h.app().behind, 2);
    h.assert_clean();
}

#[test]
fn a_submenu_the_keyboard_closed_stays_closed_under_a_pointer_that_rests() {
    let mut h = open(Page {
        menu: Some(Vec::new()),
        ..Page::default()
    });
    let item = h.rect("menu-item-1").unwrap().center();
    h.hover((item.x, item.y)).unwrap();
    assert_eq!(h.app().menu, Some(vec![1]));
    h.key(Key::Right).unwrap();
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().menu, Some(vec![]));
    for _ in 0..5 {
        h.advance(200);
        h.frame().unwrap();
        h.hover((item.x, item.y)).unwrap();
    }
    assert_eq!(h.app().menu, Some(vec![]), "nothing moved");
    h.assert_clean();
}

#[test]
fn the_wheel_over_a_dialog_does_not_scroll_what_is_behind_it() {
    let mut h = open(Page {
        options: SIZES.to_vec(),
        ..Page::default()
    });
    let list = h.rect("list").unwrap().center();
    h.scroll_at(list.x, list.y, 0.0, 30.0).unwrap();
    let scrolled = |h: &Harness<Page>| h.runtime().ui().scroll[&"list".into()].y;
    assert_eq!(scrolled(&h), 30.0);
    h.send(Msg::Ask(true));
    h.frame().unwrap();
    for (x, y) in [(list.x, list.y), (5.0, 100.0), (395.0, 355.0)] {
        assert_eq!(h.scroll_at(x, y, 0.0, 30.0).unwrap(), None, "at {x}, {y}");
        h.advance(1000);
    }
    assert_eq!(scrolled(&h), 30.0);
    h.press_key(Key::PageDown, Modifiers::NONE).unwrap();
    assert_eq!(scrolled(&h), 30.0, "nor does a key");
    h.assert_clean();
}
