//! A button with a menu and a split button, by the pointer and by the keyboard.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ButtonKind, MenuButtonInput, MenuButtonState, MenuItem, column, menu_button};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    New(MenuButtonInput),
    Save(MenuButtonInput),
    SaveNow,
}

#[derive(Default)]
struct Window {
    new: MenuButtonState,
    save: MenuButtonState,
    picked: Vec<usize>,
    saved: u32,
    disabled: bool,
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::New(input) => self.picked.extend(self.new.apply(input)),
            Msg::Save(input) => self.picked.extend(self.save.apply(input)),
            Msg::SaveNow => self.saved += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let items = [
            MenuItem::new("Gone").disabled(true),
            MenuItem::new("Folder"),
            MenuItem::new("File").access_key('i'),
        ];
        let new = menu_button(cx, "new", "New", items, self.new).on_input(Msg::New);
        let save = menu_button(cx, "save", "Save", ["Save as", "Save all"], self.save)
            .kind(ButtonKind::Primary)
            .disabled(self.disabled)
            .split(Msg::SaveNow, "More ways to save", Msg::Save);
        column(cx, "root", Space::Md, [new, save])
    }
}

fn window() -> Harness<Window> {
    Harness::new(Window::default()).size(400, 300)
}

fn focus(h: &Harness<Window>) -> Option<String> {
    h.runtime().ui().focus.as_ref().map(ToString::to_string)
}

#[test]
fn the_button_opens_its_menu_under_it_and_a_press_on_it_or_outside_closes_it() {
    let mut h = window();
    h.click("new-button").unwrap();
    let (button, menu) = (h.rect("new-button").unwrap(), h.rect("new-menu").unwrap());
    assert!(
        menu.y >= button.bottom() && menu.y < button.bottom() + 10.0,
        "{button:?} {menu:?}"
    );
    assert!((menu.x - button.x).abs() < 1.0, "{button:?} {menu:?}");
    h.click("new-button").unwrap();
    assert!(!h.app().new.open, "closed, not closed and opened again");
    h.click("new-button").unwrap();
    h.click(Selector::Point(390.0, 290.0)).unwrap();
    assert!(!h.app().new.open);
    h.click("new-button").unwrap();
    h.click("new-menu-item-1").unwrap();
    assert_eq!((h.app().picked.clone(), h.app().new.open), (vec![1], false));
    h.assert_clean();
}

#[test]
fn the_keyboard_opens_it_with_the_focus_inside_and_escape_gives_the_focus_back() {
    for opens in [Key::Enter, Key::Space, Key::Down] {
        let mut h = window();
        h.focus("new-button").unwrap();
        h.key(opens).unwrap();
        assert_eq!(focus(&h).as_deref(), Some("new-menu-item-1"), "{opens:?}");
        h.key(Key::Escape).unwrap();
        assert!(!h.app().new.open);
        assert_eq!(focus(&h).as_deref(), Some("new-button"));
        h.key(opens).unwrap();
        h.key(Key::Char('i')).unwrap();
        assert_eq!(h.app().picked, [2]);
    }
}

#[test]
fn a_split_button_acts_at_once_and_opens_its_menu_by_the_arrow() {
    let mut h = window();
    h.click("save-action").unwrap();
    assert_eq!((h.app().saved, h.app().save.open), (1, false));
    let (action, arrow) = (h.rect("save-action").unwrap(), h.rect("save-button").unwrap());
    assert!((action.height - arrow.height).abs() < 0.5, "{action:?} {arrow:?}");
    assert!(
        (arrow.x - action.right() - 1.0).abs() < 0.5,
        "side by side: {action:?} {arrow:?}"
    );
    h.click(Selector::from(zelazo_test::Find::text("More ways to save")))
        .unwrap();
    h.click("save-menu-item-1").unwrap();
    assert_eq!((h.app().saved, h.app().picked.clone()), (1, vec![1]));
    h.assert_clean();
}

#[test]
fn a_disabled_one_shows_no_menu_even_when_its_state_is_open() {
    let mut h = Harness::new(Window {
        disabled: true,
        save: MenuButtonState {
            open: true,
            by_key: true,
        },
        ..Window::default()
    })
    .size(400, 300);
    h.rect("save-menu").unwrap_err();
    assert!(h.click("save-action").is_err() || h.app().saved == 0);
}

#[test]
fn near_the_bottom_of_a_small_window_the_menu_stays_in_it() {
    let mut h = Harness::new(Window::default()).size(260, 120);
    h.click("save-button").unwrap();
    let menu = h.rect("save-menu").unwrap();
    assert!(menu.y >= 0.0 && menu.bottom() <= 120.0, "{menu:?}");
    assert!(menu.x >= 0.0 && menu.right() <= 260.0, "{menu:?}");
}

#[test]
fn the_action_of_a_split_button_closes_its_open_menu() {
    let mut h = window();
    h.click("save-button").unwrap();
    assert!(h.app().save.open);
    h.click("save-action").unwrap();
    assert_eq!((h.app().saved, h.app().save.open), (1, false));
}
