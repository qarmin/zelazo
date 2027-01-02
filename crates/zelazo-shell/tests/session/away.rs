//! A window that loses the keyboard or goes out of sight keeps nothing pressed and nothing hovered.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;
use zelazo_widgets::{button, column, text_input};

use crate::app::center;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Clicked,
    Down(Key),
    Up(Key),
}

#[derive(Default)]
struct Radio {
    heard: Vec<Msg>,
}

impl App for Radio {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.heard.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let talk = button(cx, "talk", "Hold a key to talk")
            .on_press(Msg::Clicked)
            .on_key(|key, _| matches!(key, Key::Char(_)).then_some(Msg::Down(key)))
            .on_key_up(|key, _| Some(Msg::Up(key)));
        column(
            cx,
            "page",
            Space::Md,
            [talk, text_input(cx, "name", "Name", "").build()],
        )
    }
}

fn radio() -> Session<Radio> {
    let mut session = Session::new(Server::new(Harness::new(Radio::default()).size(320, 200)));
    session.set_window_focused(true);
    session
}

/// The button goes down on "talk", whose click is heard when it comes up there.
fn press(session: &mut Session<Radio>) {
    let (x, y) = center(session, "talk");
    session.pointer_moved(x, y);
    session.button(true, 1000);
}

fn hovered(session: &Session<Radio>) -> Option<String> {
    let hover = session.harness().runtime().ui().hover.as_ref();
    hover.map(ToString::to_string)
}

fn pressed(session: &Session<Radio>) -> bool {
    session.harness().runtime().ui().pressed.is_some()
}

#[test]
fn keys_held_are_let_go_with_the_keyboard() {
    let mut session = radio();
    session.harness_mut().focus("talk").unwrap();
    session.key(Key::Char('a'));
    session.key(Key::Char('b'));
    session.set_window_focused(false);
    let heard = &session.harness().app().heard;
    let (a, b) = (Key::Char('a'), Key::Char('b'));
    assert_eq!(*heard, [Msg::Down(a), Msg::Down(b), Msg::Up(b), Msg::Up(a)]);
    session.key_up(a);
    assert_eq!(
        session.harness().app().heard.len(),
        4,
        "the system's own release comes too late"
    );
}

#[test]
fn a_button_whose_release_never_came_is_up_when_the_keyboard_is_back() {
    let mut session = radio();
    press(&mut session);
    session.set_window_focused(false);
    assert!(pressed(&session), "the press may end over another window");
    session.set_window_focused(true);
    assert!(!pressed(&session));
    session.button(false, 2000);
    assert_eq!(session.harness().app().heard, [], "nothing was clicked");
    press(&mut session);
    session.button(false, 3100);
    assert_eq!(session.harness().app().heard, [Msg::Clicked]);
}

#[test]
fn the_press_that_brings_the_keyboard_is_a_click() {
    let mut session = radio();
    session.set_window_focused(false);
    press(&mut session);
    session.set_window_focused(true);
    session.button(false, 1100);
    assert_eq!(session.harness().app().heard, [Msg::Clicked]);
}

#[test]
fn a_release_over_another_window_ends_a_press_as_before() {
    let mut session = radio();
    press(&mut session);
    session.set_window_focused(false);
    session.button(false, 1100);
    assert_eq!(session.harness().app().heard, [Msg::Clicked]);
}

#[test]
fn a_window_out_of_sight_has_nothing_hovered_and_a_minimized_one_nothing_pressed() {
    let mut session = radio();
    press(&mut session);
    session.button(false, 1100);
    assert_eq!(hovered(&session).as_deref(), Some("talk"));
    session.out_of_sight(false);
    assert_eq!(hovered(&session), None);

    press(&mut session);
    session.out_of_sight(false);
    assert!(pressed(&session), "a window that is only covered may be dragged from");
    session.out_of_sight(true);
    assert!(!pressed(&session));
}
