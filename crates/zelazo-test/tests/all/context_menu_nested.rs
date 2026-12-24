//! A context menu with submenus: the pointer and the keyboard open and close them, picks name the whole path.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::{Harness, KeyOutcome, Selector};
use zelazo_widgets::{MenuInput, MenuItem, nested_menu};

struct Menu {
    at: (f32, f32),
    shown: bool,
    open: Vec<usize>,
    picked: Vec<Vec<usize>>,
}

impl Menu {
    fn at(x: f32, y: f32) -> Self {
        Self {
            at: (x, y),
            shown: true,
            open: Vec::new(),
            picked: Vec::new(),
        }
    }
}

impl App for Menu {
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
        let root = Element::container("root");
        if !self.shown {
            return root;
        }
        let items = [
            MenuItem::new("Open"),
            MenuItem::new("Open with").submenu(["Editor", "Viewer"]),
            MenuItem::new("Sort by").access_key('s').submenu([
                MenuItem::new("Name").access_key('n'),
                MenuItem::new("Size").submenu(["Ascending", "Descending"]),
            ]),
            MenuItem::new("Delete").access_key('d').divided(),
        ];
        root.child(nested_menu(cx, "menu", self.at, &items, &self.open, |input| input))
    }
}

fn key(h: &mut Harness<Menu>, key: Key) -> KeyOutcome<MenuInput> {
    h.press_key(key, Modifiers::NONE).expect("a key press")
}

fn focus(h: &Harness<Menu>) -> Option<String> {
    h.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned())
}

#[test]
fn the_pointer_on_an_item_opens_its_submenu_beside_it_and_a_pick_names_the_path() {
    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    assert!(h.rect("menu-menu-1").is_err(), "closed at first");
    h.hover("menu-item-1").unwrap();
    assert_eq!(h.app().open, vec![1]);
    let (item, submenu) = (h.rect("menu-item-1").unwrap(), h.rect("menu-menu-1").unwrap());
    assert!(submenu.x >= item.right(), "beside its item: {item:?} {submenu:?}");
    assert!((submenu.y - item.y).abs() < 1.0, "level with it: {item:?} {submenu:?}");
    assert_eq!(
        h.runtime()
            .node()
            .find(&NodeKey::new("menu-item-1"))
            .unwrap()
            .state
            .expanded,
        Some(true)
    );
    h.hover("menu-item-1-1").unwrap();
    assert_eq!(h.app().open, vec![1], "the pointer in the submenu keeps it open");
    h.click("menu-item-1-1").unwrap();
    assert_eq!(h.app().picked, vec![vec![1, 1]]);
    assert!(!h.app().shown);
    h.assert_clean();
}

#[test]
fn the_pointer_on_another_item_closes_the_submenu_and_on_another_parent_switches_it() {
    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    h.hover("menu-item-1").unwrap();
    h.hover("menu-item-2").unwrap();
    assert_eq!(h.app().open, vec![2]);
    assert!(h.rect("menu-menu-1").is_err() && h.rect("menu-menu-2").is_ok());
    h.hover("menu-item-2-1").unwrap();
    assert_eq!(h.app().open, vec![2, 1], "a submenu of a submenu");
    let before = h.rect("menu-item-2-0").unwrap();
    h.scroll("menu-menu-2", 0.0, 100.0).unwrap();
    assert_eq!(
        h.rect("menu-item-2-0").unwrap(),
        before,
        "the submenu inside does not make its menu scroll"
    );
    h.hover("menu-item-2-0").unwrap();
    assert_eq!(
        h.app().open,
        vec![2],
        "an item of the first submenu closes the deeper one"
    );
    h.hover("menu-item-0").unwrap();
    assert_eq!(h.app().open, Vec::<usize>::new());
    h.rect("menu-menu-2").unwrap_err();
    h.assert_clean();
}

#[test]
fn a_press_on_a_parent_opens_it_and_a_press_in_a_submenu_is_not_outside() {
    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    h.click("menu-item-2").unwrap();
    assert_eq!((h.app().open.clone(), h.app().shown), (vec![2], true));
    h.click("menu-item-2-1").unwrap();
    assert_eq!((h.app().open.clone(), h.app().shown), (vec![2, 1], true));
    h.click("menu-item-2-1-0").unwrap();
    assert_eq!(h.app().picked, vec![vec![2, 1, 0]]);
    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    h.hover("menu-item-1").unwrap();
    h.click(Selector::Point(590.0, 390.0)).unwrap();
    assert!(!h.app().shown, "a press outside closes all of it");
}

#[test]
fn right_opens_a_submenu_with_the_focus_in_it_and_left_or_escape_go_back() {
    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    h.focus("menu-item-0").unwrap();
    assert_eq!(
        key(&mut h, Key::Right),
        KeyOutcome::Ignored,
        "an item without a submenu"
    );
    key(&mut h, Key::Down);
    key(&mut h, Key::Down);
    assert_eq!(focus(&h).as_deref(), Some("menu-item-2"));
    assert_eq!(key(&mut h, Key::Right), KeyOutcome::Message(MenuInput::Open(vec![2])));
    h.frame().unwrap();
    assert_eq!(
        focus(&h).as_deref(),
        Some("menu-item-2-0"),
        "the focus goes into the submenu"
    );
    key(&mut h, Key::Down);
    assert_eq!(focus(&h).as_deref(), Some("menu-item-2-1"));
    assert_eq!(
        key(&mut h, Key::Enter),
        KeyOutcome::Message(MenuInput::Open(vec![2, 1]))
    );
    h.frame().unwrap();
    assert_eq!(focus(&h).as_deref(), Some("menu-item-2-1-0"));
    assert_eq!(key(&mut h, Key::Left), KeyOutcome::Message(MenuInput::Open(vec![2])));
    h.frame().unwrap();
    assert_eq!(
        focus(&h).as_deref(),
        Some("menu-item-2-1"),
        "back on the item that opened it"
    );
    assert_eq!(
        key(&mut h, Key::Escape),
        KeyOutcome::Message(MenuInput::Open(Vec::new()))
    );
    h.frame().unwrap();
    assert_eq!(focus(&h).as_deref(), Some("menu-item-2"));
    assert_eq!(key(&mut h, Key::Escape), KeyOutcome::Message(MenuInput::Close));
    h.assert_clean();
}

#[test]
fn a_submenu_with_no_room_on_the_right_opens_on_the_left() {
    let mut h = Harness::new(Menu::at(400.0, 20.0)).size(600, 400);
    h.hover("menu-item-1").unwrap();
    let (item, submenu) = (h.rect("menu-item-1").unwrap(), h.rect("menu-menu-1").unwrap());
    assert!(submenu.right() <= item.x, "{item:?} {submenu:?}");
    assert!(submenu.x >= 0.0);
    h.assert_clean();
}

#[test]
fn letters_open_a_submenu_and_pick_in_the_menu_the_focus_is_in() {
    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    key(&mut h, Key::Down);
    key(&mut h, Key::Char('s'));
    assert_eq!(h.app().open, vec![2]);
    assert_eq!(
        focus(&h).as_deref(),
        Some("menu-item-2-0"),
        "from another item of the menu too"
    );
    key(&mut h, Key::Char('n'));
    assert_eq!(h.app().picked, vec![vec![2, 0]]);

    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    key(&mut h, Key::Char('d'));
    assert_eq!(
        h.app().picked,
        vec![vec![3]],
        "also while the focus is outside the menu"
    );
    h.assert_clean();
}

/// Moves the pointer in a straight line from `from` to `to`, `steps` moves 10 ms apart, and returns what was open on
/// the way.
fn travel(h: &mut Harness<Menu>, from: (f32, f32), to: (f32, f32), steps: u8) -> Vec<Vec<usize>> {
    let mut seen = Vec::new();
    for step in 1..=steps {
        let part = f32::from(step) / f32::from(steps);
        let at = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
        h.hover(at).expect("a move of the pointer");
        h.advance(10);
        if seen.last() != Some(&h.app().open) {
            seen.push(h.app().open.clone());
        }
    }
    seen
}

/// A menu with its second item open, the pointer near the end of that item.
fn at_the_end_of_an_open_item() -> (Harness<Menu>, (f32, f32)) {
    let mut h = Harness::new(Menu::at(20.0, 20.0)).size(600, 400);
    let item = h.rect("menu-item-1").expect("the item");
    let from = (item.right() - 40.0, item.y + item.height / 2.0);
    h.hover(from).expect("a move of the pointer");
    assert_eq!(h.app().open, vec![1]);
    (h, from)
}

#[test]
fn the_way_into_a_submenu_across_another_item_keeps_it_open() {
    let (mut h, from) = at_the_end_of_an_open_item();
    let (between, into) = (h.rect("menu-item-2").unwrap(), h.rect("menu-item-1-1").unwrap());
    let to = (into.x + 6.0, into.y + into.height - 2.0);
    let crossed = (0..100_u8).any(|step| {
        let part = f32::from(step) / 100.0;
        let (x, y) = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
        x < between.right() && y > between.y
    });
    assert!(crossed, "the way leads over the item below: {between:?} {into:?}");
    assert_eq!(travel(&mut h, from, to, 20), [vec![1]]);
    assert_eq!(
        h.runtime().ui().hover.as_ref().map(NodeKey::as_str),
        Some("menu-item-1-1")
    );
    h.assert_clean();
}

#[test]
fn a_pointer_that_stops_on_its_way_or_turns_away_takes_the_item_it_is_on() {
    let (mut h, from) = at_the_end_of_an_open_item();
    let below = h.rect("menu-item-2").unwrap();
    let stop = (below.right() - 8.0, below.y + 3.0);
    assert_eq!(travel(&mut h, from, stop, 10), [vec![1]], "on its way");
    h.advance(400);
    assert_eq!(h.app().open, vec![2], "it stopped there");

    let (mut h, from) = at_the_end_of_an_open_item();
    let down = (from.0, below.y + 10.0);
    assert_eq!(travel(&mut h, from, down, 4), [vec![1], vec![2]], "straight down");

    let (mut h, from) = at_the_end_of_an_open_item();
    travel(&mut h, from, stop, 10);
    let back = (below.x + 20.0, below.y + 10.0);
    assert_eq!(
        travel(&mut h, stop, back, 10).last(),
        Some(&vec![2]),
        "back along the item below"
    );
    let (mut h, from) = at_the_end_of_an_open_item();
    travel(&mut h, from, stop, 10);
    h.click(stop).unwrap();
    assert_eq!(h.app().open, vec![2], "a press takes what is under it");
}
