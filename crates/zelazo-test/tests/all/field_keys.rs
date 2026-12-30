//! What a text field edits with stays its own in a page that has the same keys as shortcuts.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, column, text_area, text_input};

#[derive(Clone, Debug)]
enum Msg {
    Line(String),
    Area(String),
    Page(Key),
    Press,
}

#[derive(Default)]
struct Page {
    line: String,
    area: String,
    heard: Vec<Key>,
    presses: usize,
    read_only: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Line(text) => self.line = text,
            Msg::Area(text) => self.area = text,
            Msg::Page(key) => self.heard.push(key),
            Msg::Press => self.presses += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let line = text_input(cx, "line", "Line", self.line.clone())
            .read_only(self.read_only)
            .build()
            .on_input(Msg::Line);
        let area = text_area(cx, "area", "Area", self.area.clone())
            .build()
            .on_input(Msg::Area);
        let other = button(cx, "other", "Other").on_press(Msg::Press);
        column(cx, "page", Space::Md, [line, area, other]).on_key(|key, _| Some(Msg::Page(key)))
    }
}

fn harness(read_only: bool) -> Harness<Page> {
    let page = Page {
        read_only,
        ..Page::default()
    };
    let mut h = Harness::new(page).size(300, 300);
    h.settle();
    h
}

fn heard(h: &mut Harness<Page>, keys: &[(Key, Modifiers)]) -> Vec<Key> {
    let before = h.app().heard.len();
    for &(key, modifiers) in keys {
        h.press_key(key, modifiers).expect("a key");
    }
    h.app().heard.iter().skip(before).copied().collect()
}

#[test]
fn a_field_keeps_the_keys_it_edits_with_and_leaves_the_others_to_the_page() {
    let plain = |key| (key, Modifiers::NONE);
    let editing = [
        plain(Key::Char('j')),
        plain(Key::Char('k')),
        plain(Key::Char('l')),
        plain(Key::Backspace),
        plain(Key::Home),
        plain(Key::Delete),
        plain(Key::Right),
    ];
    let mut h = harness(false);
    h.focus("line").unwrap();
    assert_eq!(heard(&mut h, &editing), []);
    assert_eq!(h.app().line, "k");
    assert_eq!(heard(&mut h, &[(Key::Char('z'), Modifiers::CTRL)]), []);
    assert_ne!(h.app().line, "k", "taken back in the field");
    let left = [
        (Key::Enter, Modifiers::CTRL),
        plain(Key::Down),
        plain(Key::F(2)),
        (Key::Left, Modifiers::ALT),
        (Key::Char('s'), Modifiers::CTRL),
    ];
    assert_eq!(heard(&mut h, &left), left.map(|(key, _)| key));
    h.focus("area").unwrap();
    assert_eq!(heard(&mut h, &editing), []);
    assert_eq!(h.app().area, "k");
    assert_eq!(heard(&mut h, &[plain(Key::Up), plain(Key::Down)]), []);
    h.focus("other").unwrap();
    assert_eq!(heard(&mut h, &editing), editing.map(|(key, _)| key));
}

#[test]
fn enter_with_ctrl_is_for_the_page_and_alone_for_the_button() {
    let mut h = harness(false);
    h.focus("other").unwrap();
    let keys = [
        (Key::Enter, Modifiers::NONE),
        (Key::Space, Modifiers::NONE),
        (Key::Enter, Modifiers::CTRL),
    ];
    assert_eq!(heard(&mut h, &keys), [Key::Enter]);
    assert_eq!(h.app().presses, 2);
}

#[test]
fn a_field_that_cannot_be_changed_leaves_letters_to_the_page() {
    let mut h = harness(true);
    h.focus("line").unwrap();
    let keys = [
        (Key::Char('j'), Modifiers::NONE),
        (Key::Delete, Modifiers::NONE),
        (Key::Left, Modifiers::NONE),
    ];
    assert_eq!(heard(&mut h, &keys), [Key::Char('j'), Key::Delete]);
}
