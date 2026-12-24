use zelazo_app::{App, Element, Key, Modifiers, Space, TOOLTIP_DELAY_MS, Task, ViewCx};
use zelazo_ir::{Cursor, Role};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{button, column, hyperlink, link};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Other,
    Visit(String),
}

const HOME: &str = "https://example.org/?a=1&b=2";

#[derive(Default)]
struct About {
    opened: u32,
}

impl App for About {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => self.opened += 1,
            Msg::Other => {}
            Msg::Visit(url) => return Task::open_url(url),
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
                hyperlink(cx, "home", "Home page", HOME, Msg::Visit),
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

#[test]
fn a_hyperlink_hands_its_address_to_the_application_and_shows_it_under_the_pointer() {
    let mut h = Harness::new(About::default()).size(300, 200);
    h.rect("home-tooltip").unwrap_err();
    h.hover("home").unwrap();
    h.advance(TOOLTIP_DELAY_MS);
    h.rect("home-tooltip").unwrap();
    assert_eq!(h.click("home").unwrap(), Some(Msg::Visit(HOME.to_owned())));
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let node = tree.nodes.iter().find(|node| node.key.as_str() == "home").unwrap();
    assert_eq!(node.role, Role::Link);
}
