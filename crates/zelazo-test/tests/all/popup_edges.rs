//! What opens under a control: lined up with it where the text begins, and the keys inside it.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::Harness;
use zelazo_theme::Color;
use zelazo_widgets::{
    ColorButtonInput, ColorButtonState, DropdownInput, DropdownState, MenuButtonInput, MenuButtonState, button,
    color_button, column, dropdown, menu_button, with_tooltip,
};

#[derive(Clone, Debug)]
enum Msg {
    Menu(MenuButtonInput),
    Color(ColorButtonInput),
    Pick(DropdownInput),
    Other,
}

struct Page {
    direction: WritingDirection,
    menu: MenuButtonState,
    color: ColorButtonState,
    pick: DropdownState,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Menu(input) => drop(self.menu.apply(input)),
            Msg::Color(input) => drop(self.color.apply(input)),
            Msg::Pick(input) => drop(self.pick.apply(input)),
            Msg::Other => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| {
            let items = ["Save", "Save under another name in the same folder", "Print"];
            let menu = menu_button(cx, "menu", "File", items, self.menu).on_input(Msg::Menu);
            let color = color_button(cx, "color", "Color", &self.color, Msg::Color);
            let options = ["One", "Two", "Three"].map(str::to_owned);
            let pick = dropdown(cx, "pick", "Pick", &options, self.pick, 160.0, Msg::Pick);
            let hinted = button(cx, "hinted", "Go").on_press(Msg::Other);
            let hinted = with_tooltip(cx, "hint", hinted, "Goes to the page that was open before this one");
            let ends = button(cx, "last", "Last").on_press(Msg::Other);
            column(cx, "page", Space::Md, [menu, color, pick, hinted, ends])
        })
    }
}

fn page(direction: WritingDirection, height: u32) -> Harness<Page> {
    Harness::new(Page {
        direction,
        menu: MenuButtonState::default(),
        color: ColorButtonState::new(Color::rgb(1, 2, 3)),
        pick: DropdownState::default(),
    })
    .size(600, height)
}

#[test]
fn what_opens_under_a_control_begins_where_the_control_begins() {
    let popups = [("menu-button", "menu-menu"), ("color-button", "color-picker")];
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        for (control, popup) in popups {
            let mut h = page(direction, 600);
            h.click(control).unwrap();
            let (over, under) = (h.rect(control).unwrap(), h.rect(popup).unwrap());
            assert!(under.width > over.width, "{popup}");
            match direction {
                WritingDirection::Ltr => assert_eq!(under.x, over.x, "{popup}"),
                WritingDirection::Rtl => assert_eq!(under.right(), over.right(), "{popup}"),
            }
        }
    }
    let mut h = page(WritingDirection::Rtl, 600);
    h.hover("hinted").unwrap();
    h.advance(2000);
    assert_eq!(
        h.rect("hint-tooltip").unwrap().right(),
        h.rect("hinted").unwrap().right()
    );
}

#[test]
fn tab_goes_round_in_an_open_menu_and_escape_gives_the_focus_back() {
    let mut h = page(WritingDirection::Ltr, 600);
    let focus = |h: &Harness<Page>| h.runtime().ui().focus.as_ref().map(ToString::to_string);
    h.focus("menu-button").unwrap();
    h.key(Key::Down).unwrap();
    let visited: Vec<_> = (0..4)
        .map(|_| {
            h.key(Key::Tab).unwrap();
            focus(&h).unwrap()
        })
        .collect();
    assert_eq!(
        visited,
        [
            "menu-menu-item-1",
            "menu-menu-item-2",
            "menu-menu-item-0",
            "menu-menu-item-1"
        ]
    );
    h.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("menu-menu-item-0"));
    h.key(Key::Escape).unwrap();
    assert_eq!((focus(&h).as_deref(), h.app().menu.open), (Some("menu-button"), false));
    h.key(Key::Tab).unwrap();
    assert_eq!(focus(&h).as_deref(), Some("color-button"));
}

#[test]
fn tab_closes_an_open_dropdown_and_goes_on() {
    let mut h = page(WritingDirection::Ltr, 600);
    let focus = |h: &Harness<Page>| h.runtime().ui().focus.as_ref().map(ToString::to_string);
    h.focus("pick-trigger").unwrap();
    h.key(Key::Enter).unwrap();
    assert!(h.app().pick.open);
    h.key(Key::Tab).unwrap();
    assert_eq!((focus(&h).as_deref(), h.app().pick.open), (Some("hinted"), false));
    h.click("pick-trigger").unwrap();
    h.click("pick-option-1").unwrap();
    assert_eq!(h.app().pick.selected, Some(1));
    assert_eq!(focus(&h).as_deref(), Some("pick-trigger"));
}
