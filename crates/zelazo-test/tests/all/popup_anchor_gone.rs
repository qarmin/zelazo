//! A popup whose anchor is scrolled out of sight is hidden with it, so it closes as by a press outside it.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Anchor, Dimension, FlexDirection, Layer, LayoutStyle, NodeKey, Overflow, Size};
use zelazo_test::Harness;
use zelazo_widgets::{DropdownInput, DropdownState, MenuButtonInput, MenuButtonState, dropdown, menu_button};

const FRUITS: [&str; 3] = ["Apple", "Pear", "Plum"];

#[derive(Clone, Debug)]
enum Msg {
    Menu(MenuButtonInput),
    Fruit(DropdownInput),
}

#[derive(Default)]
struct Page {
    menu: MenuButtonState,
    picked: Option<usize>,
    fruit: DropdownState,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Menu(input) => self.picked = self.menu.apply(input).or(self.picked),
            Msg::Fruit(input) => {
                self.fruit.apply(input, &FRUITS);
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let filler = Element::container("filler").layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(100.0),
                height: Dimension::Px(1000.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(300.0),
                    height: Dimension::Px(200.0),
                },
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .child(menu_button(cx, "export", "Export", FRUITS, self.menu).on_input(Msg::Menu))
            .child(dropdown(cx, "fruit", "Fruit", &FRUITS, &self.fruit, 160.0, Msg::Fruit))
            .child(filler)
    }
}

#[test]
fn a_menu_scrolled_away_with_its_button_closes_and_gives_the_focus_back() {
    let mut h = Harness::new(Page::default()).size(320, 300);
    h.focus("export-button").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    let focus = |h: &Harness<Page>| h.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned());
    assert!(focus(&h).is_some_and(|key| key.starts_with("export-menu-item")));

    h.scroll_at(20.0, 190.0, 0.0, 10.0).unwrap();
    h.frame().unwrap();
    assert!(h.rect("export-menu").is_ok(), "a part of the button is still in sight");

    h.scroll_at(20.0, 190.0, 0.0, 300.0).unwrap();
    h.frame().unwrap();
    assert!(h.rect("export-menu").is_err(), "closed");
    assert_eq!(focus(&h).as_deref(), Some("export-button"));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().picked, None, "no key reaches an item nobody sees");
}

#[test]
fn the_list_of_a_dropdown_closes_the_same_way() {
    let mut h = Harness::new(Page::default()).size(320, 300);
    h.click("fruit-trigger").unwrap();
    h.frame().unwrap();
    assert!(h.app().fruit.open);
    h.scroll_at(20.0, 190.0, 0.0, 300.0).unwrap();
    h.frame().unwrap();
    assert!(!h.app().fruit.open);
    h.scroll_at(20.0, 190.0, 0.0, -300.0).unwrap();
    h.frame().unwrap();
    assert!(!h.app().fruit.open, "and stays closed when the field comes back");
    h.assert_clean();
}

/// A card that a press outside closes, with a field in a box that scrolls and suggestions under the field, which hear
/// nothing of presses outside them.
#[derive(Default)]
struct Card {
    closed: bool,
}

impl App for Card {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.closed = true;
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        let sized = |height: f32| LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(height),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        let suggestions = Element::container("suggestions")
            .layer(Layer::Popup)
            .layout(sized(40.0))
            .anchored(Anchor::default());
        let body = Element::container("body")
            .layout(LayoutStyle {
                overflow_y: Overflow::Scroll,
                ..sized(100.0)
            })
            .child(Element::container("field").layout(sized(20.0)).child(suggestions))
            .child(Element::container("filler").layout(sized(1000.0)));
        Element::container("card")
            .layout(sized(150.0))
            .child(body)
            .on_press_outside(())
    }
}

#[test]
fn a_popup_scrolled_away_that_hears_no_press_outside_leaves_the_card_around_it_open() {
    let mut h = Harness::new(Card::default()).size(320, 300);
    h.frame().unwrap();
    assert!(
        h.layout()
            .unwrap()
            .get(&NodeKey::new("suggestions"))
            .is_some_and(|placed| placed.visible)
    );
    h.scroll_at(20.0, 90.0, 0.0, 300.0).unwrap();
    h.frame().unwrap();
    assert!(
        h.layout()
            .unwrap()
            .get(&NodeKey::new("suggestions"))
            .is_some_and(|placed| !placed.visible)
    );
    assert!(!h.app().closed);
}
