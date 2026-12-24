//! What scrolls goes on scrolling: neither the wheel nor a finger is taken over by a box that comes under it on the way.
use zelazo_app::{App, Element, Modifiers, Task, ViewCx, Wheel};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{Harness, Selector};

const AT: (f32, f32) = (150.0, 150.0);
/// Longer than the wheel may rest and still belong to the same box.
const REST_MS: u64 = 600;

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

fn boxed(key: &str, size: Size<Dimension>, layout: LayoutStyle) -> Element<Wheel> {
    Element::container(key).layout(LayoutStyle {
        size,
        shrink: 0.0,
        ..layout
    })
}

fn column() -> LayoutStyle {
    LayoutStyle {
        direction: FlexDirection::Column,
        overflow_y: Overflow::ScrollHidden,
        ..LayoutStyle::default()
    }
}

fn row() -> LayoutStyle {
    LayoutStyle {
        overflow_x: Overflow::ScrollHidden,
        ..LayoutStyle::default()
    }
}

/// A page of 300 by 300: 200 of nothing, a list of 200 by 400 of content, a number that steps by the wheel, a row that
/// scrolls sideways, and nothing again.
#[derive(Default)]
struct Page {
    steps: usize,
}

impl App for Page {
    type Msg = Wheel;

    fn update(&mut self, _: Wheel) -> Task<Wheel> {
        self.steps += 1;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Wheel> {
        let plain = |key: &str, width: f32, height: f32| boxed(key, px(width, height), LayoutStyle::default());
        let list = boxed("list", px(300.0, 200.0), column()).child(plain("rows", 300.0, 400.0));
        let tiles = boxed("tiles", px(300.0, 100.0), row()).child(plain("strip", 900.0, 100.0));
        boxed("page", px(300.0, 300.0), column()).with_children([
            plain("above", 300.0, 200.0),
            list,
            plain("number", 300.0, 100.0).on_wheel(Some),
            tiles,
            plain("below", 300.0, 900.0),
        ])
    }
}

/// Only a row that scrolls sideways.
struct Strip;

impl App for Strip {
    type Msg = Wheel;

    fn update(&mut self, _: Wheel) -> Task<Wheel> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Wheel> {
        let strip = boxed("strip", px(900.0, 300.0), LayoutStyle::default());
        boxed("tiles", px(300.0, 300.0), row()).child(strip)
    }
}

fn finger_to(ui: &mut Harness<Page>, y: f32) {
    ui.layout().expect("a frame");
    ui.drag_to(AT.0, y).expect("a finger that moves");
}

fn open() -> Harness<Page> {
    Harness::new(Page::default()).size(300, 300)
}

fn offset<A: App>(ui: &Harness<A>, key: &str) -> (f64, f64) {
    let scroll = &ui.runtime().ui().scroll;
    scroll.get(&key.into()).map_or((0.0, 0.0), |at| (at.x, at.y))
}

/// A turn over what the last frame shows, as in a window.
fn turn<A: App>(ui: &mut Harness<A>, dx: f32, dy: f32) -> Option<String> {
    ui.layout().expect("a frame");
    let turned = ui.scroll_at(AT.0, AT.1, dx, dy).expect("a turn of the wheel");
    turned.map(|key| key.to_string())
}

#[test]
fn a_page_that_scrolls_does_not_stop_at_a_list_or_a_number_that_comes_under_the_pointer() {
    let mut ui = open();
    for _ in 0..12 {
        assert_eq!(turn(&mut ui, 0.0, 40.0).as_deref(), Some("page"));
        ui.advance(16);
    }
    assert_eq!((offset(&ui, "page").1, offset(&ui, "list").1), (480.0, 0.0));
    assert_eq!(ui.app().steps, 0);
}

#[test]
fn a_wheel_that_rested_moved_or_got_a_key_looks_again_for_what_is_under_it() {
    let mut ui = open();
    turn(&mut ui, 0.0, 100.0);
    ui.advance(REST_MS);
    assert_eq!(turn(&mut ui, 0.0, 40.0).as_deref(), Some("list"));

    let mut ui = open();
    turn(&mut ui, 0.0, 100.0);
    ui.layout().unwrap();
    let elsewhere = ui.scroll_at(AT.0, AT.1 + 20.0, 0.0, 40.0).unwrap();
    assert_eq!(elsewhere, Some("list".into()));

    let mut ui = open();
    turn(&mut ui, 0.0, 100.0);
    ui.set_modifiers(Modifiers::ALT);
    assert_eq!(turn(&mut ui, 0.0, 40.0).as_deref(), Some("list"));
}

#[test]
fn a_list_at_its_end_lets_the_page_go_on_only_after_a_rest() {
    let mut ui = open();
    ui.scroll("page", 0.0, 100.0).unwrap();
    for step in 0..10 {
        let moved = turn(&mut ui, 0.0, 40.0);
        assert_eq!(moved.as_deref(), (step < 5).then_some("list"));
        ui.advance(100);
    }
    assert_eq!((offset(&ui, "list").1, offset(&ui, "page").1), (200.0, 100.0));
    ui.advance(REST_MS);
    assert_eq!(turn(&mut ui, 0.0, 40.0).as_deref(), Some("page"));
}

#[test]
fn a_turn_the_held_box_cannot_make_goes_to_one_that_can() {
    let mut ui = open();
    for _ in 0..5 {
        turn(&mut ui, 0.0, 80.0);
    }
    assert_eq!(turn(&mut ui, 30.0, 0.0).as_deref(), Some("tiles"));
    assert_eq!((offset(&ui, "page").1, offset(&ui, "tiles").0), (400.0, 30.0));
    assert_eq!(turn(&mut ui, 0.0, 40.0).as_deref(), Some("page"));
}

#[test]
fn shift_turns_the_wheel_sideways() {
    let mut ui = open();
    ui.scroll("page", 0.0, 400.0).unwrap();
    ui.set_modifiers(Modifiers::SHIFT);
    assert_eq!(turn(&mut ui, 0.0, 40.0).as_deref(), Some("tiles"));
    assert_eq!(
        turn(&mut ui, 30.0, 0.0).as_deref(),
        Some("tiles"),
        "swapped by the system"
    );
    assert_eq!((offset(&ui, "page").1, offset(&ui, "tiles").0), (400.0, 70.0));
}

#[test]
fn a_finger_that_drags_the_page_does_not_scroll_the_list_that_comes_under_the_press() {
    let mut ui = open().drag_scrolls(true);
    ui.press_down(Selector::Point(AT.0, 190.0)).unwrap();
    for step in 1..=9 {
        finger_to(&mut ui, 190.0 - 20.0 * step as f32);
    }
    assert_eq!((offset(&ui, "page").1, offset(&ui, "list").1), (180.0, 0.0));
    ui.release(Selector::Point(AT.0, 10.0)).unwrap();
}

#[test]
fn a_finger_that_came_back_scrolls_the_list_it_was_put_on() {
    let mut ui = open().drag_scrolls(true);
    ui.scroll("page", 0.0, 100.0).unwrap();
    ui.scroll("list", 0.0, 150.0).unwrap();
    ui.press_down(Selector::Point(AT.0, 290.0)).unwrap();
    finger_to(&mut ui, 200.0);
    finger_to(&mut ui, 20.0);
    finger_to(&mut ui, 0.0);
    let at_end = (offset(&ui, "list").1, offset(&ui, "page").1);
    finger_to(&mut ui, 60.0);
    assert_eq!(at_end.0, 200.0);
    assert_eq!((offset(&ui, "list").1, offset(&ui, "page").1), (140.0, at_end.1));
}

#[test]
fn a_finger_does_not_turn_the_wheel_of_a_node_or_a_row_across_its_way() {
    let mut ui = open().drag_scrolls(true);
    ui.scroll("page", 0.0, 300.0).unwrap();
    ui.layout().unwrap();
    ui.drag(Selector::Point(AT.0, AT.1), Selector::Point(AT.0, AT.1 - 60.0))
        .unwrap();
    assert_eq!((ui.app().steps, offset(&ui, "page").1), (0, 360.0));

    let mut ui = Harness::new(Strip).size(300, 300).drag_scrolls(true);
    ui.drag(Selector::Point(AT.0, 200.0), Selector::Point(AT.0, 100.0))
        .unwrap();
    assert_eq!(offset(&ui, "tiles"), (0.0, 0.0), "up and down is not along the row");
    ui.drag(Selector::Point(200.0, AT.1), Selector::Point(100.0, AT.1))
        .unwrap();
    assert_eq!(offset(&ui, "tiles"), (100.0, 0.0));
}
