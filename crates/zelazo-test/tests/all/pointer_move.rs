//! The pointer moving over a node, and the wheel turned over one that takes it.

use zelazo_app::{App, Element, Key, Modifiers, PointerMove, Task, ViewCx, Wheel};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Role, Size};
use zelazo_test::{Harness, KeyOutcome, Selector};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Moved(PointerMove),
    Wheel(Wheel),
    Drag,
}

#[derive(Default)]
struct Page {
    moves: Vec<PointerMove>,
    wheels: Vec<Wheel>,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Moved(moved) => self.moves.push(moved),
            Msg::Wheel(wheel) => self.wheels.push(wheel),
            Msg::Drag => {}
        }
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let canvas = Element::new("canvas", Role::Canvas)
            .named("Canvas")
            .on_pointer_move(|moved| (moved.x < 80.0).then_some(Msg::Moved(moved)))
            .child(Element::container("mark").layout(sized(20.0, 20.0)));
        let slider = Element::new("zoom", Role::Group)
            .named("Zoom")
            .on_wheel(|wheel| (wheel.dx == 0.0).then_some(Msg::Wheel(wheel)));
        let dragged = Element::container("dragged").on_drag(|_| Msg::Drag);
        Element::new("list", Role::ScrollView)
            .named("Page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::Scroll,
                ..sized(150.0, 200.0)
            })
            .child(canvas.layout(sized(100.0, 100.0)))
            .child(slider.layout(sized(400.0, 40.0)))
            .child(dragged.layout(sized(100.0, 20.0)))
            .child(Element::container("rest").layout(sized(100.0, 400.0)))
    }
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

fn page() -> Harness<Page> {
    Harness::new(Page::default()).size(300, 300)
}

#[test]
fn a_move_is_told_with_its_place_size_and_modifiers_once_for_a_point() {
    let mut h = page();
    h.set_modifiers(Modifiers::SHIFT);
    h.hover((10.0, 12.0)).unwrap();
    h.hover((10.0, 12.0)).unwrap();
    h.hover((30.0, 40.0)).unwrap();
    let first = PointerMove {
        x: 10.0,
        y: 12.0,
        width: 100.0,
        height: 100.0,
        modifiers: Modifiers::SHIFT,
    };
    assert_eq!(
        h.app().moves,
        [
            first,
            PointerMove {
                x: 30.0,
                y: 40.0,
                ..first
            }
        ]
    );
}

#[test]
fn a_move_the_node_does_not_want_and_one_outside_or_with_the_button_down_tell_nothing() {
    let mut h = page();
    h.hover((90.0, 10.0)).unwrap();
    h.hover((10.0, 190.0)).unwrap();
    h.press_down((10.0, 10.0)).unwrap();
    h.drag_to(20.0, 20.0).unwrap();
    assert_eq!(h.app().moves, []);
}

#[test]
fn a_node_that_only_hears_moves_and_the_wheel_is_no_tab_stop() {
    let mut h = page();
    let KeyOutcome::FocusMoved(to) = h.key(Key::Tab).unwrap() else {
        return;
    };
    assert!(!["canvas", "zoom"].contains(&to.as_str()), "{to}");
}

#[test]
fn the_wheel_goes_to_the_node_under_it_before_the_page_scrolls() {
    let mut h = page();
    let moved = h.scroll_at(20.0, 110.0, 0.0, 48.0).unwrap();
    assert_eq!(moved.map(|key| key.to_string()), Some("zoom".to_owned()));
    let [wheel] = h.app().wheels[..] else {
        panic!("{:?}", h.app().wheels);
    };
    assert_eq!((wheel.dy, wheel.x, wheel.y, wheel.width), (48.0, 20.0, 10.0, 400.0));
    assert_eq!(h.rect("zoom").unwrap().y, 100.0, "the page stays");

    h.scroll_at(20.0, 110.0, 30.0, 0.0).unwrap();
    assert_eq!(
        h.rect("zoom").unwrap().x,
        -30.0,
        "a wheel it did not want scrolls the page"
    );
    h.scroll_at(20.0, 10.0, 0.0, 48.0).unwrap();
    assert_eq!(h.rect("zoom").unwrap().y, 52.0, "beside it the page scrolls");
    h.scroll(Selector::from("zoom"), 0.0, 10.0).unwrap();
    assert_eq!(h.app().wheels.len(), 2);
}
