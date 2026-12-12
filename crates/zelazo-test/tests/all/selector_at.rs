//! A point of a node named by its key: a tap on a canvas lands where the test says in the canvas's own pixels.
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Role, Size};
use zelazo_test::{Harness, HarnessError, Selector};
use zelazo_widgets::{button, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Down(f32, f32),
    Tap,
    Other,
}

#[derive(Default)]
struct Board {
    seen: Vec<Msg>,
}

impl App for Board {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.seen.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let canvas = Element::new("board", Role::Canvas)
            .named("Board")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(100.0),
                },
                ..LayoutStyle::default()
            })
            .on_pointer_down(|press| Msg::Down(press.x, press.y))
            .on_press(Msg::Tap);
        column(
            cx,
            "page",
            Space::Md,
            [button(cx, "other", "Other").on_press(Msg::Other), canvas],
        )
    }
}

#[test]
fn a_point_of_a_node_is_pressed_in_its_own_pixels() {
    let mut ui = Harness::new(Board::default()).size(320, 240);
    ui.click(Selector::at("board", 30.0, 70.0)).unwrap();
    assert_eq!(ui.app().seen, [Msg::Down(30.0, 70.0), Msg::Tap]);

    let board = ui.rect("board").unwrap();
    let other = ui.rect("other").unwrap();
    ui.click(Selector::at("board", other.x - board.x + 2.0, other.y - board.y + 2.0))
        .unwrap();
    assert_eq!(
        ui.app().seen[2..],
        [Msg::Other],
        "a point outside the node presses what lies there, as a user would"
    );

    assert!(matches!(
        ui.click(Selector::at("missing", 1.0, 1.0)),
        Err(HarnessError::NoSuchNode(_))
    ));
}
