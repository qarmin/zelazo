//! The keys in an open menu go on from the item the pointer came to last, whatever has the focus.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::WritingDirection::{self, Ltr, Rtl};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{MenuInput, MenuItem, nested_menu, text_input};

struct Page {
    open: Vec<usize>,
    picked: Vec<Vec<usize>>,
    shown: bool,
    direction: WritingDirection,
}

impl App for Page {
    type Msg = MenuInput;

    fn update(&mut self, msg: MenuInput) -> Task<MenuInput> {
        match msg {
            MenuInput::Pick(path) => {
                self.picked.push(path);
                self.shown = false;
            }
            MenuInput::Open(path) => self.open = path,
            MenuInput::Close => self.shown = false,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<MenuInput> {
        cx.directed(self.direction, |cx| {
            let root = Element::container("root").child(text_input(cx, "name", "Name", "").build());
            if !self.shown {
                return root;
            }
            let items = [
                MenuItem::new("Open"),
                MenuItem::new("Copy"),
                MenuItem::new("Sort by").submenu([
                    MenuItem::new("Nothing").disabled(true),
                    MenuItem::new("Name"),
                    MenuItem::new("Size"),
                ]),
                MenuItem::new("Print").disabled(true),
                MenuItem::new("Delete"),
            ];
            root.child(nested_menu(cx, "menu", (300.0, 40.0), &items, &self.open, |input| {
                input
            }))
        })
    }
}

fn harness(direction: WritingDirection) -> Harness<Page> {
    let page = Page {
        open: Vec::new(),
        picked: Vec::new(),
        shown: true,
        direction,
    };
    let mut h = Harness::new(page).size(600, 400);
    h.focus("name").expect("the field");
    h
}

fn key(h: &mut Harness<Page>, key: Key) -> KeyOutcome<MenuInput> {
    h.press_key(key, Modifiers::NONE).expect("a key press")
}

fn focus(h: &Harness<Page>) -> &str {
    h.runtime().ui().focus.as_ref().map_or("", |key| key.as_str())
}

#[test]
fn the_arrows_go_on_from_the_item_under_the_pointer_and_pass_disabled_ones() {
    let mut h = harness(Ltr);
    h.hover("menu-item-1").unwrap();
    assert_eq!(focus(&h), "name", "pointing alone moves no focus");
    key(&mut h, Key::Up);
    assert_eq!(focus(&h), "menu-item-0");
    key(&mut h, Key::Down);
    assert_eq!(
        focus(&h),
        "menu-item-1",
        "the pointer rests: the keys go on from the focus"
    );
    h.hover("menu-item-4").unwrap();
    key(&mut h, Key::Up);
    assert_eq!(focus(&h), "menu-item-2");
    h.hover("menu-item-4").unwrap();
    key(&mut h, Key::Down);
    assert_eq!(focus(&h), "menu-item-4", "the last item");
    h.hover("menu-item-3").unwrap();
    key(&mut h, Key::Up);
    assert_eq!(focus(&h), "menu-item-2", "a disabled item is not pointed at");
    h.assert_clean();
}

#[test]
fn enter_picks_the_item_under_the_pointer() {
    for pick in [Key::Enter, Key::Space] {
        let mut h = harness(Ltr);
        key(&mut h, Key::Down);
        assert_eq!(focus(&h), "menu-item-0");
        h.hover("menu-item-1").unwrap();
        assert_eq!(key(&mut h, pick), KeyOutcome::Message(MenuInput::Pick(vec![1])));
        h.frame().unwrap();
        assert_eq!((h.app().picked.clone(), focus(&h)), (vec![vec![1]], "name"));
    }
}

#[test]
fn a_submenu_the_pointer_opened_is_entered_by_the_key_that_leads_there_and_passed_by_down() {
    for (direction, onward, back) in [(Ltr, Key::Right, Key::Left), (Rtl, Key::Left, Key::Right)] {
        for enter in [onward, Key::Enter] {
            let mut h = harness(direction);
            h.hover("menu-item-2").unwrap();
            h.frame().unwrap();
            assert_eq!((h.app().open.clone(), focus(&h)), (vec![2], "name"));
            key(&mut h, enter);
            assert_eq!(
                focus(&h),
                "menu-item-2-1",
                "{direction:?} {enter:?}: its first enabled item"
            );
            key(&mut h, back);
            h.frame().unwrap();
            assert_eq!((h.app().open.clone(), focus(&h)), (vec![], "menu-item-2"));
            h.assert_clean();
        }
        let mut h = harness(direction);
        h.hover("menu-item-2").unwrap();
        h.frame().unwrap();
        key(&mut h, Key::Down);
        h.frame().unwrap();
        assert_eq!(focus(&h), "menu-item-4");
        assert_eq!(h.app().open, Vec::<usize>::new(), "the submenu left behind closes");
        h.assert_clean();
    }
}

#[test]
fn a_menu_that_closed_takes_the_item_with_it() {
    let mut h = harness(Ltr);
    h.hover("menu-item-1").unwrap();
    h.send(MenuInput::Close);
    h.frame().unwrap();
    key(&mut h, Key::Down);
    assert_eq!(focus(&h), "name");
}
