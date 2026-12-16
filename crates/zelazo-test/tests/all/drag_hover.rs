use zelazo_app::{App, DragMove, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Size};
use zelazo_test::Harness;

#[derive(Clone, Debug)]
enum Msg {
    Moved,
    Over(bool),
}

#[derive(Default)]
struct Board {
    target_hovered: bool,
    hovers: Vec<bool>,
}

fn at(x: f32, width: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(0.0),
            left: Some(x),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(40.0),
        },
        ..LayoutStyle::default()
    }
}

impl App for Board {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Over(over) = msg {
            self.target_hovered = over;
            self.hovers.push(over);
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("board")
            .layout(at(0.0, 200.0))
            .child(
                Element::container("source")
                    .layout(at(0.0, 50.0))
                    .on_drag(|_: DragMove| Msg::Moved),
            )
            .child(Element::container("target").layout(at(100.0, 50.0)).on_hover(Msg::Over))
    }
}

#[test]
fn a_node_hears_the_pointer_come_and_go_while_another_is_dragged() {
    let mut h = Harness::new(Board::default()).size(200, 60);
    h.press_at((10.0, 10.0), zelazo_app::Modifiers::NONE, 1).unwrap();
    h.drag_to(60.0, 10.0).unwrap();
    h.drag_to(120.0, 10.0).unwrap();
    assert!(h.app().target_hovered, "{:?}", h.app().hovers);
    h.drag_to(180.0, 10.0).unwrap();
    assert!(!h.app().target_hovered, "{:?}", h.app().hovers);
    h.release((180.0, 10.0)).unwrap();
}
