//! A menu bar through the harness: titles open their menus, the pointer and the arrows move between them, a pick or a
//! press outside closes them.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::Dimension;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{Menu, MenuBarInput, MenuBarState, button, column, menu_bar};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Bar(MenuBarInput),
    Other,
}

#[derive(Default)]
struct Window {
    bar: MenuBarState,
    picked: Vec<(usize, usize)>,
    /// What is above the bar and how high the bar is, when not as high as a control.
    place: Option<(f32, f32)>,
}

fn menus() -> [Menu; 2] {
    [
        Menu::new("File", ["New", "Open", "Quit"]),
        Menu::new("Edit", ["Undo", "Redo"]),
    ]
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Bar(input) = msg {
            self.picked.extend(self.bar.apply(input, 2));
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        if let Some((above, height)) = self.place {
            let bar = menu_bar(cx, "bar", &menus(), self.bar, Msg::Bar).map_node(|mut node| {
                node.layout.size.height = Dimension::Px(height);
                node.layout.margin.top = above;
                node
            });
            return Element::container("root").child(bar);
        }
        column(
            cx,
            "root",
            Space::Md,
            [
                menu_bar(cx, "bar", &menus(), self.bar, Msg::Bar),
                button(cx, "other", "Other").on_press(Msg::Other),
            ],
        )
    }
}

#[test]
fn a_title_opens_its_menu_and_an_item_picks_and_closes_it() {
    let mut h = Harness::new(Window::default()).size(400, 300);
    h.click("bar-0").unwrap();
    assert_eq!(h.app().bar.open, Some(0));
    let menu = h.rect("bar-0-menu").unwrap();
    let title = h.rect("bar-0").unwrap();
    assert!(
        (menu.y - title.bottom()).abs() <= 1.0,
        "under its title: {menu:?} {title:?}"
    );
    h.click("bar-0-menu-item-1").unwrap();
    assert_eq!((h.app().picked.clone(), h.app().bar.open), (vec![(0, 1)], None));
    h.assert_clean();
}

#[test]
fn pressing_the_open_title_again_closes_it_and_a_press_outside_too() {
    let mut h = Harness::new(Window::default()).size(400, 300);
    h.click("bar-0").unwrap();
    h.click("bar-0").unwrap();
    assert_eq!(h.app().bar.open, None, "closed, not closed and opened again");
    h.click("bar-1").unwrap();
    h.click(Selector::Point(380.0, 280.0)).unwrap();
    assert_eq!(h.app().bar.open, None);
}

#[test]
fn with_a_menu_open_the_pointer_and_the_arrows_go_to_the_others_and_escape_closes() {
    let mut h = Harness::new(Window::default()).size(400, 300);
    h.hover("bar-1").unwrap();
    assert_eq!(h.app().bar.open, None, "hovering opens nothing while all are closed");
    h.click("bar-0").unwrap();
    h.hover("bar-1").unwrap();
    assert_eq!(h.app().bar.open, Some(1));
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(h.app().bar.open, Some(0));
    h.focus("bar-0-menu-item-0").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().picked, vec![(0, 1)]);
    h.click(Selector::key("bar-1")).unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert_eq!(h.app().bar.open, None);
    h.assert_clean();
}

#[test]
fn down_on_a_focused_title_opens_its_menu_and_down_or_tab_goes_into_it() {
    for into in [Key::Down, Key::Tab] {
        let mut h = Harness::new(Window::default()).size(400, 300);
        let focus = |h: &Harness<Window>| h.runtime().ui().focus.as_ref().map(ToString::to_string);
        h.focus("bar-1").unwrap();
        h.press_key(Key::Down, Modifiers::NONE).unwrap();
        assert_eq!(h.app().bar.open, Some(1));
        h.press_key(into, Modifiers::NONE).unwrap();
        assert_eq!(h.app().bar.open, Some(1), "{into:?} leaves it open");
        assert_eq!(focus(&h).as_deref(), Some("bar-1-menu-item-0"));
        h.press_key(Key::Enter, Modifiers::NONE).unwrap();
        assert_eq!(h.app().picked, vec![(1, 0)]);
        assert_eq!(focus(&h).as_deref(), Some("bar-1"), "the menu gives the focus back");
    }
}

#[test]
fn a_menu_does_not_cover_its_title_in_a_low_a_high_or_a_bottom_bar() {
    for (above, height) in [(0.0, 24.0), (0.0, 48.0), (268.0, 32.0)] {
        let mut h = Harness::new(Window {
            place: Some((above, height)),
            ..Window::default()
        })
        .size(400, 300);
        h.click("bar-0").unwrap();
        let (title, menu) = (h.rect("bar-0").unwrap(), h.rect("bar-0-menu").unwrap());
        assert!(
            menu.y >= title.bottom() - 0.5 || menu.bottom() <= title.y + 0.5,
            "{height} high, {above} down: {title:?} {menu:?}"
        );
        assert!(menu.y >= 0.0 && menu.bottom() <= 300.0, "{menu:?}");
        h.click(Selector::Point(title.x + 5.0, title.bottom() - 1.0)).unwrap();
        assert_eq!(h.app().bar.open, None, "the title closes its menu");
        assert_eq!(h.app().picked, []);
    }
}
