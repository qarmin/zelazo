//! `ViewCx::focus_on_show`: a dialog that opens hands the keyboard focus to its first field, once per opening.
use zelazo_app::{App, Element, Key, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::button;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Toggle,
}

#[derive(Default)]
struct Dialog {
    open: bool,
}

impl App for Dialog {
    type Msg = Msg;

    fn update(&mut self, Msg::Toggle: Msg) -> Task<Msg> {
        self.open = !self.open;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let root = Element::container("root").child(button(cx, "toggle", "Toggle").on_press(Msg::Toggle));
        if !self.open {
            return root;
        }
        cx.focus_on_show("first");
        root.child(button(cx, "first", "First").on_press(Msg::Toggle))
            .child(button(cx, "second", "Second").on_press(Msg::Toggle))
    }
}

fn focused(ui: &Harness<Dialog>) -> Option<String> {
    ui.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned())
}

#[test]
fn a_node_asked_to_focus_when_it_shows_gets_the_focus_once_per_showing() {
    let mut ui = Harness::new(Dialog::default()).size(320, 240);
    ui.frame().unwrap();
    assert_eq!(focused(&ui), None, "nothing asks while closed");
    ui.send(Msg::Toggle);
    ui.frame().unwrap();
    assert_eq!(
        focused(&ui).as_deref(),
        Some("first"),
        "the dialog opens with the focus on its first field"
    );
    ui.focus("second").unwrap();
    ui.frame().unwrap();
    assert_eq!(
        focused(&ui).as_deref(),
        Some("second"),
        "a build of the open dialog leaves the focus where it went"
    );
    ui.send(Msg::Toggle);
    ui.send(Msg::Toggle);
    ui.frame().unwrap();
    assert_eq!(focused(&ui).as_deref(), Some("first"), "the next opening asks again");
    assert!(ui.failures().unwrap().is_empty());
}

/// A list that shows only in a window wide enough for it, with the focus asked for in every build.
struct Panes;

impl App for Panes {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.focus_on_show("list");
        let root = Element::container("root").child(button(cx, "other", "Other").on_press(Msg::Toggle));
        if cx.window_size().0 < 600.0 {
            return root;
        }
        root.child(button(cx, "list", "List").on_press(Msg::Toggle))
    }
}

#[test]
fn a_request_for_a_node_not_in_the_view_yet_waits_for_it() {
    let mut ui = Harness::new(Panes).size(320, 240);
    ui.frame().unwrap();
    assert_eq!(ui.runtime().ui().focus, None);
    ui.resize(800, 240);
    ui.frame().unwrap();
    assert_eq!(ui.runtime().ui().focus, Some("list".into()));
    ui.focus("other").unwrap();
    ui.resize(900, 240);
    ui.frame().unwrap();
    assert_eq!(ui.runtime().ui().focus, Some("other".into()), "asked and answered once");
    ui.assert_clean();
}

#[test]
fn a_key_and_a_click_before_any_frame_meet_the_view_of_the_window() {
    let mut ui = Harness::new(Panes).size(800, 240);
    assert!(matches!(ui.key(Key::Enter).unwrap(), KeyOutcome::Message(_)));
    let mut ui = Harness::new(Panes).size(800, 240);
    ui.settle();
    assert!(ui.click("list").unwrap().is_some());
}
