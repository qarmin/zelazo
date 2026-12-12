//! A pointer that rests while the content moves under it: the window hovers what is under it now, as browsers and Qt
//! do, without waiting for the pointer to move.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Show,
    Hovered(bool),
    Row,
}

#[derive(Default)]
struct Page {
    shown: bool,
    hovers: Vec<bool>,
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

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Show => self.shown = true,
            Msg::Hovered(over) => self.hovers.push(over),
            Msg::Row => {}
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let card = Element::container("card")
            .layout(sized(100.0, 40.0))
            .on_hover(Msg::Hovered);
        let rows = (0..20).map(|row| {
            Element::container(format!("row-{row}"))
                .layout(sized(100.0, 20.0))
                .on_press(Msg::Row)
        });
        let list = Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                ..sized(100.0, 100.0)
            })
            .with_children(rows);
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(if self.shown {
                card
            } else {
                Element::container("gap").layout(sized(100.0, 40.0))
            })
            .child(list)
    }
}

fn session() -> Session<Page> {
    let mut session = Session::new(Server::new(Harness::new(Page::default()).size(200, 200)));
    session.scene().expect("the first frame");
    session
}

fn hovered(session: &Session<Page>) -> Option<String> {
    session
        .harness()
        .runtime()
        .ui()
        .hover
        .as_ref()
        .map(|key| key.as_str().to_owned())
}

#[test]
fn a_node_that_appears_under_a_resting_pointer_hears_it_came() {
    let mut session = session();
    session.pointer_moved(50.0, 20.0);
    session.scene().unwrap();
    session.harness_mut().send(Msg::Show);
    session.scene().expect("the frame with the card");
    assert_eq!(hovered(&session).as_deref(), Some("card"));
    assert_eq!(session.harness().app().hovers, [true]);
}

#[test]
fn a_wheel_turn_under_a_resting_pointer_hovers_the_row_that_came_under_it() {
    let mut session = session();
    session.pointer_moved(50.0, 50.0);
    session.scene().unwrap();
    assert_eq!(hovered(&session).as_deref(), Some("row-0"));
    session.wheel(0.0, 40.0);
    session.scene().unwrap();
    assert_eq!(
        hovered(&session).as_deref(),
        Some("row-2"),
        "40 units down: two rows of 20"
    );
}

#[test]
fn what_a_control_client_hovers_stays_until_the_pointer_moves() {
    let mut session = session();
    session.pointer_moved(50.0, 50.0);
    session.scene().unwrap();
    let request = r#"{"jsonrpc":"2.0","id":1,"method":"input","params":{"action":"hover","target":{"key":"row-3"}}}"#;
    let answer = session.request(request).expect("an answer");
    assert!(!answer.contains("error"), "{answer}");
    session.scene().unwrap();
    assert_eq!(
        hovered(&session).as_deref(),
        Some("row-3"),
        "not taken back by the resting pointer"
    );
    session.pointer_moved(50.0, 51.0);
    session.scene().unwrap();
    assert_eq!(hovered(&session).as_deref(), Some("row-0"));
}
