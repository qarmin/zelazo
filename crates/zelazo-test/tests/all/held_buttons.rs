//! A press of the secondary or the middle button that lasts (`Element::pressed_by`).

use zelazo_app::{App, DragMove, Element, Modifiers, PointerButton, Task, ViewCx};
use zelazo_ir::{Cursor, Dimension, LayoutStyle, Role, Size};
use zelazo_test::{Harness, Selector};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Down(PointerButton),
    Drag(DragMove),
    Drop(PointerButton),
    Up,
    Menu(&'static str),
    Click,
}

struct Canvas {
    told: Vec<Msg>,
    menu: bool,
    card: bool,
}

impl App for Canvas {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.told.push(msg);
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let canvas = Element::new("canvas", Role::Canvas)
            .named("Canvas")
            .pressed_by(PointerButton::Secondary)
            .pressed_by(PointerButton::Middle)
            .on_pointer_down(|press| Msg::Down(press.button))
            .on_drag(Msg::Drag)
            .on_drop(|drop| Msg::Drop(drop.button))
            .on_pointer_up(Msg::Up)
            .on_press(Msg::Click)
            .cursor(Cursor::Grab)
            .layout(sized(200.0));
        let canvas = if self.menu {
            canvas.on_context_menu(|_| Msg::Menu("canvas"))
        } else {
            canvas
        };
        let card = Element::new("card", Role::Group)
            .named("Card")
            .on_context_menu(|_| Msg::Menu("card"))
            .layout(sized(40.0));
        let canvas = if self.card { canvas.child(card) } else { canvas };
        Element::container("root").child(canvas)
    }
}

fn sized(side: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(side),
            height: Dimension::Px(side),
        },
        ..LayoutStyle::default()
    }
}

fn canvas(menu: bool) -> Harness<Canvas> {
    Harness::new(Canvas {
        told: Vec::new(),
        menu,
        card: true,
    })
    .size(300, 300)
}

const FROM: Selector = Selector::Point(100.0, 100.0);

#[test]
fn the_middle_button_drags_a_canvas_and_clicks_nothing() {
    let mut h = canvas(false);
    h.button_down(FROM, PointerButton::Middle, Modifiers::CTRL).unwrap();
    assert_eq!(h.held_button(), Some(PointerButton::Middle));
    h.drag_to(101.0, 100.0).unwrap();
    h.drag_to(260.0, 90.0).unwrap();
    h.button_up(Selector::Point(260.0, 90.0), PointerButton::Middle)
        .unwrap();
    let [
        Msg::Down(PointerButton::Middle),
        Msg::Drag(first),
        Msg::Drag(second),
        Msg::Up,
        Msg::Drop(PointerButton::Middle),
    ] = h.app().told[..]
    else {
        panic!("{:?}", h.app().told);
    };
    assert_eq!(
        (first.dx, first.started, first.button),
        (1.0, true, PointerButton::Middle)
    );
    assert_eq!(
        (second.x, second.dx, second.dy, second.started),
        (260.0, 159.0, -10.0, false)
    );
    assert_eq!((second.width, second.modifiers), (200.0, Modifiers::CTRL));
    assert_eq!(h.held_button(), None);
}

#[test]
fn a_menu_on_the_same_node_opens_on_a_release_that_dragged_nothing() {
    let mut h = canvas(true);
    h.button_down(FROM, PointerButton::Secondary, Modifiers::NONE).unwrap();
    h.drag_to(102.0, 101.0).unwrap();
    let opened = h
        .button_up(Selector::Point(102.0, 101.0), PointerButton::Secondary)
        .unwrap();
    assert_eq!(opened, Some(Msg::Menu("canvas")));
    assert_eq!(
        h.app().told,
        [Msg::Down(PointerButton::Secondary), Msg::Up, Msg::Menu("canvas")]
    );

    let mut h = canvas(true);
    h.drag_with(PointerButton::Secondary, FROM, Selector::Point(150.0, 100.0))
        .unwrap();
    let told = &h.app().told;
    assert!(!told.contains(&Msg::Menu("canvas")), "{told:?}");
    assert!(
        matches!(told[1], Msg::Drag(drag) if (drag.dx - 50.0).abs() < 0.01),
        "the first step makes up for the wait: {told:?}"
    );
}

#[test]
fn a_node_inside_with_a_menu_goes_first() {
    let mut h = canvas(true);
    assert_eq!(h.context_click("card").unwrap(), Some(Msg::Menu("card")));
    assert_eq!(h.app().told, [Msg::Menu("card")]);
    assert_eq!(h.held_button(), None);
}

#[test]
fn a_lost_press_ends_with_a_release_and_no_drop() {
    let mut h = canvas(true);
    h.button_down(FROM, PointerButton::Secondary, Modifiers::NONE).unwrap();
    h.pointer_leave();
    assert_eq!(h.app().told, [Msg::Down(PointerButton::Secondary), Msg::Up]);
    assert_eq!(
        h.button_up(FROM, PointerButton::Secondary).unwrap(),
        None,
        "there is nothing to let go"
    );
}

#[test]
fn one_button_at_a_time_holds_the_node_and_its_cursor_stays_outside_of_it() {
    let mut h = canvas(false);
    h.button_down(FROM, PointerButton::Middle, Modifiers::NONE).unwrap();
    h.button_down(FROM, PointerButton::Secondary, Modifiers::NONE).unwrap();
    assert_eq!(h.held_button(), Some(PointerButton::Middle));
    h.drag_to(290.0, 290.0).unwrap();
    assert_eq!(h.cursor(), Cursor::Grab);
    h.button_up(Selector::Point(290.0, 290.0), PointerButton::Middle)
        .unwrap();
    assert_eq!(h.cursor(), Cursor::Arrow);

    let mut h = canvas(false);
    h.press_down(FROM).unwrap();
    h.button_down(FROM, PointerButton::Middle, Modifiers::NONE).unwrap();
    assert_eq!(h.app().told, [Msg::Down(PointerButton::Primary)]);
}
