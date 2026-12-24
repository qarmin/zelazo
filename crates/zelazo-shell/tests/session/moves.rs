//! What the window sums up to one step a frame, and the buttons beside the main one.

use zelazo_app::{App, DragMove, Element, PointerButton, PointerMove, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Role, Size};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;

#[derive(Clone, Debug)]
enum Msg {
    Moved(PointerMove),
    Drag(DragMove),
    Up,
}

#[derive(Default)]
struct Canvas {
    moves: Vec<f32>,
    drags: Vec<f32>,
    ups: u32,
}

impl App for Canvas {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Moved(moved) => self.moves.push(moved.x),
            Msg::Drag(drag) => self.drags.push(drag.dx),
            Msg::Up => self.ups += 1,
        }
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let canvas = Element::new("canvas", Role::Canvas)
            .named("Canvas")
            .on_pointer_move(|moved| Some(Msg::Moved(moved)))
            .pressed_by(PointerButton::Middle)
            .on_drag(Msg::Drag)
            .on_pointer_up(Msg::Up)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(200.0),
                },
                ..LayoutStyle::default()
            });
        Element::container("root").child(canvas)
    }
}

fn canvas() -> Session<Canvas> {
    let mut session = Session::new(Server::new(Harness::new(Canvas::default()).size(300, 300)));
    session.paint().expect("a frame");
    session
}

#[test]
fn the_moves_of_one_frame_are_one_message_and_leaving_the_node_does_not_lose_the_last() {
    let mut session = canvas();
    let frames = session.harness().frames_rendered();
    for x in 1..=100 {
        session.pointer_moved(x as f32, 50.0);
    }
    assert_eq!(
        session.harness().frames_rendered(),
        frames,
        "nothing is laid out for a move"
    );
    assert!(session.needs_frame());
    session.paint().unwrap();
    assert_eq!(session.harness().app().moves, [100.0]);

    session.pointer_moved(150.0, 50.0);
    session.pointer_moved(250.0, 50.0);
    session.paint().unwrap();
    assert_eq!(session.harness().app().moves, [100.0, 150.0]);
}

#[test]
fn the_middle_button_drags_once_a_frame_and_its_release_ends_it() {
    let mut session = canvas();
    session.pointer_moved(10.0, 50.0);
    session.other_button(PointerButton::Middle, true);
    session.pointer_moved(20.0, 50.0);
    session.pointer_moved(40.0, 50.0);
    session.button(true, 0);
    session.button(false, 10);
    session.pointer_moved(45.0, 50.0);
    session.other_button(PointerButton::Middle, false);
    session.other_button(PointerButton::Middle, false);
    let app = session.harness().app();
    assert_eq!((app.drags.iter().sum::<f32>(), app.ups), (35.0, 1));
    assert_eq!(app.moves, [10.0], "a drag is no move");
}
