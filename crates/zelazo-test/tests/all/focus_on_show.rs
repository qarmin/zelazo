//! `ViewCx::focus_on_show`: a dialog that opens hands the keyboard focus to its first field, once per opening.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;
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
