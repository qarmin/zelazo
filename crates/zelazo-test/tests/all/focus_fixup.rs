//! A control that goes disabled or hidden while it has the focus loses it.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Down,
    Hide,
}

struct Counter {
    value: u32,
    shown: bool,
}

impl App for Counter {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Down => self.value = self.value.saturating_sub(1),
            Msg::Hide => self.shown = false,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut children = vec![button(cx, "down", "Down").disabled(self.value == 0).on_press(Msg::Down)];
        if self.shown {
            children.push(button(cx, "hide", "Hide").on_press(Msg::Hide));
        }
        column(cx, "root", Space::Md, children)
    }
}

fn focus(h: &Harness<Counter>) -> Option<String> {
    h.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned())
}

#[test]
fn a_button_that_disables_itself_drops_the_focus() {
    let mut h = Harness::new(Counter { value: 1, shown: true }).size(300, 200);
    h.focus("down").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().value, 0);
    assert_eq!(focus(&h), None);
}

#[test]
fn a_focused_node_that_leaves_the_view_drops_the_focus() {
    let mut h = Harness::new(Counter { value: 1, shown: true }).size(300, 200);
    h.focus("hide").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.tree().unwrap();
    assert_eq!(focus(&h), None);
}
