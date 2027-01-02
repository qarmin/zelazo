//! Access keys and the first letters of a name: a menu bar worked without the pointer, a letter picks an item, letters
//! go to the row of a list.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{
    ElementExt, Menu, MenuBarInput, MenuBarState, MenuItem, column, menu_bar, select_list, text_input,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Bar(MenuBarInput),
    Text(String),
    Row(usize),
}

#[derive(Default)]
struct Window {
    bar: MenuBarState,
    text: String,
    row: Option<usize>,
    picked: Vec<(usize, usize)>,
    without_keys: bool,
}

const ROWS: [&str; 4] = ["Alpha", "Beta", "Berlin", "Gamma"];

fn menus(without_keys: bool) -> Vec<Menu> {
    if without_keys {
        return vec![Menu::new("File", ["New"])];
    }
    let gone = MenuItem::new("Close").access_key('c').disabled(true);
    vec![
        Menu::new(
            "File",
            [
                gone,
                MenuItem::new("New").access_key('n'),
                MenuItem::new("Notes"),
                MenuItem::new("Quit").access_key('Q'),
            ],
        )
        .access_key('F'),
        Menu::new("Edit", ["Undo", "Redo"]).access_key('e'),
        Menu::new("Empty", [MenuItem::new("Nothing").disabled(true)]).access_key('m'),
    ]
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Bar(input) => self.picked.extend(self.bar.apply(input, 3)),
            Msg::Text(text) => self.text = text,
            Msg::Row(row) => self.row = Some(row),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let field = text_input(cx, "field", "Text", self.text.clone())
            .build()
            .on_input(Msg::Text);
        column(
            cx,
            "root",
            Space::Md,
            [
                menu_bar(cx, "bar", &menus(self.without_keys), self.bar, Msg::Bar),
                field,
                select_list(cx, "rows", "Rows", ROWS, self.row).on_select(Msg::Row),
            ],
        )
    }
}

fn typing() -> Harness<Window> {
    let mut h = Harness::new(Window::default()).size(500, 500);
    h.focus("field").expect("the field");
    h
}

fn focus(h: &Harness<Window>) -> Option<String> {
    h.runtime().ui().focus.as_ref().map(ToString::to_string)
}

fn alt(h: &mut Harness<Window>, letter: char) {
    h.press_key(Key::Char(letter), Modifiers::ALT).expect("a key press");
}

#[test]
fn alt_and_a_letter_open_a_menu_a_letter_picks_and_the_focus_goes_back() {
    let mut h = typing();
    alt(&mut h, 'f');
    assert_eq!(h.app().bar.open, Some(0));
    assert_eq!(
        focus(&h).as_deref(),
        Some("bar-0-menu-item-1"),
        "the first that can be picked"
    );
    h.key(Key::Char('q')).unwrap();
    assert_eq!((h.app().picked.clone(), h.app().bar.open), (vec![(0, 3)], None));
    assert_eq!(focus(&h).as_deref(), Some("field"));
    assert_eq!(h.app().text, "", "no letter of the menu reaches the field");
    h.assert_clean();
}

#[test]
fn f10_opens_the_first_menu_and_the_arrows_walk_the_bar_with_the_focus() {
    let mut h = typing();
    h.key(Key::F(10)).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("bar-0-menu-item-1"));
    h.key(Key::Right).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("bar-1-menu-item-0"));
    h.key(Key::Down).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("bar-1-menu-item-1"));
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().bar.open, Some(0));
    h.key(Key::F(10)).unwrap();
    assert_eq!(h.app().bar.open, None);
    assert_eq!(focus(&h).as_deref(), Some("field"));
    h.assert_clean();
}

#[test]
fn alt_alone_goes_to_the_menu_bar_and_back() {
    let mut h = typing();
    h.key(Key::Alt).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("bar-0-menu-item-1"));
    h.key(Key::Alt).unwrap();
    assert_eq!(h.app().bar.open, None);
    assert_eq!(focus(&h).as_deref(), Some("field"));
    h.assert_clean();
}

#[test]
fn escape_closes_a_menu_opened_by_its_key_also_one_with_nothing_to_pick() {
    for letter in ['f', 'm'] {
        let mut h = typing();
        alt(&mut h, letter);
        assert!(h.app().bar.open.is_some());
        h.key(Key::Escape).unwrap();
        assert_eq!(h.app().bar.open, None, "Alt+{letter}");
    }
}

#[test]
fn a_disabled_item_takes_no_letter_and_one_without_a_key_is_found_by_its_name() {
    let mut h = typing();
    alt(&mut h, 'f');
    h.key(Key::Char('c')).unwrap();
    assert_eq!(h.app().bar.open, Some(0));
    assert!(h.app().picked.is_empty());
    h.key(Key::Escape).unwrap();
    alt(&mut h, 'e');
    h.key(Key::Char('r')).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("bar-1-menu-item-1"));
    assert!(h.app().picked.is_empty(), "it is only marked");
}

#[test]
fn a_bar_without_access_keys_leaves_f10_and_alt_alone() {
    let app = Window {
        without_keys: true,
        ..Window::default()
    };
    let mut h = Harness::new(app).size(500, 500);
    h.key(Key::F(10)).unwrap();
    alt(&mut h, 'f');
    assert_eq!(h.app().bar.open, None);
}

#[test]
fn the_letter_of_a_title_and_of_an_item_is_underlined() {
    let mut h = typing();
    alt(&mut h, 'f');
    let underlined = |key: &str| {
        let node = h.runtime().node().find(&key.into()).expect(key);
        node.style.effects.text_decoration.underline_at
    };
    assert_eq!(underlined("bar-1-label"), Some(0), "the E of Edit");
    assert_eq!(underlined("bar-2-label"), Some(1), "the m of Empty");
    assert_eq!(underlined("bar-0-menu-item-3-label"), Some(0), "the Q of Quit");
    assert_eq!(
        underlined("bar-0-menu-item-0-label"),
        None,
        "a disabled item has no key"
    );
    assert_eq!(underlined("bar-0-menu-item-2-label"), None);
}

#[test]
fn letters_choose_the_row_of_a_list_that_starts_with_them() {
    let mut h = typing();
    h.click("rows-0").unwrap();
    for letter in ['b', 'e', 'r'] {
        h.key(Key::Char(letter)).unwrap();
    }
    assert_eq!(h.app().row, Some(2));
    h.advance(2000);
    h.key(Key::Char('g')).unwrap();
    assert_eq!(h.app().row, Some(3));
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().row, Some(3), "a shortcut is no letter");
}
