//! A node without a cursor: hidden over it, back everywhere else.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_protocol::Server;
use zelazo_shell::{Cursor, Finger, Session};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, label};

use crate::app::center;

/// A film, with a bar that comes up over it.
struct Film;

impl App for Film {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let picture = Element::new("film", Role::Video)
            .named("Film")
            .cursor(Cursor::Hidden)
            .child(label("title", "A title over the picture"))
            .child(button(cx, "stop", "Stop").on_press(()).cursor(Cursor::Pointer));
        column(
            cx,
            "page",
            Space::Md,
            [picture, button(cx, "close", "Close").on_press(())],
        )
    }
}

#[test]
fn a_hidden_cursor_is_back_over_another_node_and_when_the_pointer_or_a_finger_leaves() {
    let mut session = Session::new(Server::new(Harness::new(Film).size(320, 200)));
    let over = |session: &mut Session<Film>, key: &str| {
        let (x, y) = center(session, key);
        session.pointer_moved(x, y);
        session.cursor()
    };
    assert_eq!(
        over(&mut session, "title"),
        Cursor::Hidden,
        "what lies in it has its parent's"
    );
    assert_eq!(over(&mut session, "stop"), Cursor::Pointer);
    assert_eq!(over(&mut session, "title"), Cursor::Hidden);
    assert_eq!(over(&mut session, "close"), Cursor::Arrow);
    assert_eq!(over(&mut session, "title"), Cursor::Hidden);
    session.pointer_left();
    assert_eq!(session.cursor(), Cursor::Arrow);
    over(&mut session, "title");
    let at = center(&mut session, "title");
    session.touch(1, Finger::Down, at, 100);
    session.touch(1, Finger::Up, at, 120);
    assert_eq!(session.cursor(), Cursor::Arrow, "no pointer rests on a touch screen");
}
