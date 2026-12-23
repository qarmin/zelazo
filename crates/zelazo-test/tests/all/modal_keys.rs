//! A key never reaches what a modal dialog covers.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{button, column, dialog, dialog_with_width};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Ok,
}

#[derive(Default)]
struct Page {
    open: bool,
    opened: u32,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => {
                self.open = true;
                self.opened += 1;
            }
            Msg::Ok => self.open = false,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut root = column(
            cx,
            "root",
            Space::Md,
            [
                button(cx, "open", "Open").on_press(Msg::Open),
                button(cx, "after", "After").on_press(Msg::Ok),
            ],
        );
        if self.open {
            root = root.child(dialog(
                cx,
                "confirm",
                "Sure?",
                [button(cx, "ok", "OK").on_press(Msg::Ok)],
            ));
        }
        root
    }
}

#[test]
fn a_key_after_a_dialog_opened_goes_into_it_and_not_to_the_button_that_opened_it() {
    let mut h = Harness::new(Page::default()).size(400, 300);
    h.focus("open").unwrap();
    assert_eq!(
        h.press_key(Key::Enter, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Open)
    );
    assert_eq!(
        h.press_key(Key::Enter, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Ok),
        "the focus moved into the dialog first"
    );
    assert_eq!(h.app().opened, 1, "the button behind the dialog was not pressed again");
}

#[test]
fn a_dialog_without_anything_to_focus_takes_the_focus_away_from_what_it_covers() {
    struct Notice;
    impl App for Notice {
        type Msg = Msg;

        fn update(&mut self, _: Msg) -> Task<Msg> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<Msg> {
            column(
                cx,
                "root",
                Space::Md,
                [
                    button(cx, "open", "Open").on_press(Msg::Open),
                    dialog(cx, "note", "Saved", []),
                ],
            )
        }
    }
    let mut h = Harness::new(Notice).size(400, 300);
    h.focus("open").unwrap();
    assert_eq!(h.press_key(Key::Enter, Modifiers::NONE).unwrap(), KeyOutcome::Ignored);
    assert_eq!(h.runtime().ui().focus, None);
}

#[test]
fn tab_from_behind_a_dialog_goes_to_its_first_node() {
    let mut h = Harness::new(Page::default()).size(400, 300);
    h.focus("open").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(
        h.press_key(Key::Tab, Modifiers::NONE).unwrap(),
        KeyOutcome::FocusMoved(zelazo_ir::NodeKey::new("ok"))
    );
}

#[test]
fn the_focus_returns_to_the_button_that_opened_a_dialog_once_it_closes() {
    let mut h = Harness::new(Page::default()).size(400, 300);
    h.focus("open").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(
        h.press_key(Key::Enter, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Ok)
    );
    assert!(!h.app().open);
    assert_eq!(
        h.press_key(Key::Tab, Modifiers::NONE).unwrap(),
        KeyOutcome::FocusMoved(zelazo_ir::NodeKey::new("after")),
        "Tab goes on from the button that opened the dialog"
    );
}

#[test]
fn a_dialog_wider_than_the_window_shrinks_to_it() {
    struct Wide;
    impl App for Wide {
        type Msg = Msg;

        fn update(&mut self, _: Msg) -> Task<Msg> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<Msg> {
            let ok = button(cx, "ok", "OK").on_press(Msg::Ok).into();
            column(cx, "page", Space::Md, []).child(dialog_with_width(cx, "wide", "Wide", 600.0, [ok]))
        }
    }
    for (window, card) in [(320, 320.0), (800, 600.0)] {
        let mut h = Harness::new(Wide).size(window, 300);
        assert_eq!(h.rect("wide").unwrap().width, card);
        h.assert_clean();
    }
}
