//! A node without a cursor: hidden over it, back everywhere else.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_protocol::Server;
use zelazo_shell::{Cursor, Finger, Session};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, column, label, text_input};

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

/// A letter with its text.
struct Letter(String);

impl App for Letter {
    type Msg = String;

    fn update(&mut self, text: String) -> Task<String> {
        self.0 = text;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        column(
            cx,
            "page",
            Space::Md,
            [
                text_input(cx, "text", "Text", self.0.clone())
                    .build()
                    .on_input(|text| text),
                text_input(cx, "sent", "Sent", "once").read_only(true).build(),
                button(cx, "send", "Send").on_press(String::new()),
            ],
        )
    }
}

fn typing(key: &str) -> Session<Letter> {
    let mut session = Session::new(Server::new(Harness::new(Letter(String::new())).size(320, 200)));
    session.set_window_focused(true);
    let (x, y) = center(&mut session, key);
    session.pointer_moved(x, y);
    session.button(true, 0);
    session.button(false, 0);
    session
}

#[test]
fn typing_hides_the_pointer_until_the_mouse_moves_turns_or_clicks() {
    let mut session = typing("text");
    assert_eq!(session.cursor(), Cursor::Text);
    let (x, y) = center(&mut session, "text");
    for (name, comes_back) in [
        (
            "move",
            (|session, (x, y)| session.pointer_moved(x + 1.0, y)) as fn(&mut Session<Letter>, (f32, f32)),
        ),
        ("wheel", |session, _| session.wheel(0.0, 1.0)),
        ("press", |session, _| session.button(true, 5000)),
        ("other window", |session, _| session.set_window_focused(false)),
    ] {
        session.button(false, 5000);
        session.set_window_focused(true);
        session.pointer_moved(x, y);
        session.key(Key::Char('a'));
        assert_eq!(session.cursor(), Cursor::Hidden, "{name}");
        session.pointer_moved(x, y);
        assert_eq!(session.cursor(), Cursor::Hidden, "{name}: told again where it is");
        comes_back(&mut session, (x, y));
        assert_eq!(session.cursor(), Cursor::Text, "{name}");
    }
    session.set_window_focused(true);
    session.ime_preedit("\u{3042}", None);
    assert_eq!(session.cursor(), Cursor::Hidden, "an input method types too");
    session.set_typing_hides_pointer(false);
    session.key(Key::Char('a'));
    assert_eq!(session.cursor(), Cursor::Text, "the user does not want it");
}

#[test]
fn keys_that_write_nothing_leave_the_pointer() {
    let mut session = typing("text");
    for (key, modifiers) in [
        (Key::Left, Modifiers::NONE),
        (Key::Tab, Modifiers::NONE),
        (Key::Char('c'), Modifiers::CTRL),
    ] {
        session.key_with(key, modifiers);
        assert_eq!(session.cursor(), Cursor::Text, "{key:?}");
    }
    for field in ["sent", "send"] {
        let mut session = typing(field);
        let before = session.cursor();
        session.key(Key::Char('a'));
        assert_eq!(session.cursor(), before, "{field}");
    }
}
