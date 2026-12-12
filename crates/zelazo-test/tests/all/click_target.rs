//! A click aimed by key at a node that listens for nothing lands where a user's press would: on the nearest
//! ancestor that listens, as a click at a point and a `Find` selector already did.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::Harness;

#[derive(Default)]
struct Card {
    opened: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
}

fn sized(element: Element<Msg>, side: f32) -> Element<Msg> {
    element.layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(side),
            height: Dimension::Px(side),
        },
        ..LayoutStyle::default()
    })
}

impl App for Card {
    type Msg = Msg;

    fn update(&mut self, Msg::Open: Msg) -> Task<Msg> {
        self.opened += 1;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        sized(Element::container("card"), 100.0)
            .named("Card")
            .child(sized(Element::container("icon"), 20.0))
            .child(Element::text("label", "Open me"))
            .on_press(Msg::Open)
    }
}

#[test]
fn a_click_on_an_icon_by_key_presses_the_card_it_lies_in() {
    let mut ui = Harness::new(Card::default()).size(200, 200);
    assert_eq!(ui.click("icon").unwrap(), Some(Msg::Open));
    assert_eq!(ui.click("label").unwrap(), Some(Msg::Open));
    assert_eq!(ui.app().opened, 2);
}

#[derive(Default)]
struct Wheel {
    downs: Vec<f32>,
}

impl App for Wheel {
    type Msg = f32;

    fn update(&mut self, y: f32) -> Task<f32> {
        self.downs.push(y);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let row = |index: usize| {
            Element::text(format!("row_{index}"), format!("Row {index}")).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(20.0),
                },
                ..LayoutStyle::default()
            })
        };
        Element::container("wheel")
            .layout(LayoutStyle {
                direction: zelazo_ir::FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children((0..5).map(row))
            .on_pointer_down(|press| press.y)
    }
}

#[test]
fn a_row_named_by_key_is_pressed_in_its_own_centre_not_in_the_centre_of_what_listens() {
    let mut ui = Harness::new(Wheel::default()).size(200, 200);
    ui.click("row_3").unwrap();
    ui.click("row_0").unwrap();
    assert_eq!(ui.app().downs, [70.0, 10.0]);
}
