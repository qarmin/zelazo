use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Cursor, Role};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{button, column, link};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Other,
}

#[derive(Default)]
struct About {
    opened: u32,
}

impl App for About {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if msg == Msg::Open {
            self.opened += 1;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                button(cx, "other", "Other").on_press(Msg::Other),
                link("licence", "MIT or Apache-2.0", Msg::Open),
            ],
        )
    }
}

#[test]
fn a_link_is_pressed_by_the_pointer_and_by_the_keyboard_and_shows_a_hand() {
    let mut h = Harness::new(About::default()).size(300, 200);
    assert_eq!(h.click("licence").unwrap(), Some(Msg::Open));
    let rect = h.rect("licence").unwrap();
    assert_eq!(h.cursor_at(rect.x + 2.0, rect.y + 2.0), Cursor::Pointer);
    h.focus("other").unwrap();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(
        h.press_key(Key::Enter, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Open)
    );
    assert_eq!(h.app().opened, 2);
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let node = tree.nodes.iter().find(|node| node.key.as_str() == "licence").unwrap();
    assert_eq!(node.role, Role::Link);
}
