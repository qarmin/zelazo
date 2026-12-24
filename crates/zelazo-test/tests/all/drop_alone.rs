//! `Element::on_drop` on a node that does not listen for the moves of the drag.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, Selector};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pressed,
    Dropped(f32, f32),
}

#[derive(Default)]
struct Board(Vec<Msg>);

impl App for Board {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.0.push(msg);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let card = Element::container("card")
            .width(40.0)
            .height(40.0)
            .on_press(Msg::Pressed)
            .on_drop(|drop| Msg::Dropped(drop.x, drop.y));
        Element::container("root").child(card)
    }
}

#[test]
fn a_release_after_a_move_is_a_drop_and_one_without_a_move_a_press() {
    let mut h = Harness::new(Board::default()).size(300, 200);
    h.click("card").unwrap();
    assert_eq!(h.app().0, [Msg::Pressed]);
    h.press_down(Selector::Point(10.0, 10.0)).unwrap();
    assert_eq!(h.drag_to(120.0, 90.0).unwrap(), None, "nobody asked for the moves");
    h.release(Selector::Point(120.0, 90.0)).unwrap();
    assert_eq!(h.app().0, [Msg::Pressed, Msg::Dropped(120.0, 90.0)]);
    h.assert_clean();
}
