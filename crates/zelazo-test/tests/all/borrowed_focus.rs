//! What had the focus before a modal gets it back when the modal closes, and not while it is still open.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, dialog, row};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Next,
    Save,
    Close,
}

#[derive(Default)]
struct Wizard {
    opened: u32,
    open: bool,
    step: u32,
    saving: bool,
}

impl App for Wizard {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => {
                self.opened += 1;
                self.open = true;
            }
            Msg::Next => self.step += 1,
            Msg::Save => self.saving = true,
            Msg::Close => self.open = false,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let page = column(cx, "page", Space::Md, [button(cx, "open", "Open").on_press(Msg::Open)]);
        if !self.open {
            return page;
        }
        cx.focus_on_show("next");
        let act = if self.step == 0 {
            button(cx, "next", "Next").on_press(Msg::Next)
        } else {
            button(cx, "save", "Save").disabled(self.saving).on_press(Msg::Save)
        };
        let close = button(cx, "close", "Close").on_press(Msg::Close);
        page.child(dialog(
            cx,
            "wizard",
            "Wizard",
            [row(cx, "acts", Space::Sm, [act, close])],
        ))
    }
}

fn opened() -> Harness<Wizard> {
    let mut h = Harness::new(Wizard::default()).size(400, 300);
    h.focus("open").unwrap_or_else(|error| panic!("{error:?}"));
    h.key(Key::Enter).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(focus(&mut h).as_deref(), Some("next"));
    h
}

fn focus(h: &mut Harness<Wizard>) -> Option<String> {
    h.tree().unwrap_or_else(|error| panic!("{error:?}"));
    h.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned())
}

#[test]
fn a_part_that_leaves_an_open_modal_does_not_send_the_focus_behind_it() {
    let mut h = opened();
    h.key(Key::Enter).unwrap();
    assert_eq!(focus(&mut h), None, "the step with the button is gone");
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().opened, 1, "nothing behind the dialog hears the key");
    h.key(Key::Tab).unwrap();
    assert_eq!(focus(&mut h).as_deref(), Some("save"));
    h.key(Key::Enter).unwrap();
    assert_eq!(focus(&mut h), None, "the button that saves is disabled meanwhile");
    h.key(Key::Tab).unwrap();
    h.key(Key::Enter).unwrap();
    assert!(!h.app().open);
    assert_eq!(focus(&mut h).as_deref(), Some("open"));
}

#[test]
fn a_modal_that_closes_after_its_focus_went_nowhere_still_gives_it_back() {
    let mut h = opened();
    h.key(Key::Enter).unwrap();
    assert_eq!(focus(&mut h), None);
    h.click("close").unwrap();
    assert_eq!(focus(&mut h).as_deref(), Some("open"));
}

#[test]
fn a_press_on_the_empty_part_of_a_modal_keeps_the_way_back() {
    let mut h = opened();
    h.click("wizard-title").unwrap();
    assert_eq!(focus(&mut h), None);
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!((h.app().opened, h.app().step), (1, 0), "no key goes anywhere");
    h.click("close").unwrap();
    assert_eq!(focus(&mut h).as_deref(), Some("open"));
}
