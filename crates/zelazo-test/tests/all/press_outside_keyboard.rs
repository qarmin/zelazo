//! A popup that closes on a press outside it stays open while an on-screen keyboard types into its field: the keys
//! act for the focused field inside it.
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, column, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Note(String),
    Letter,
    Close,
    Other,
}

struct Notes {
    note: String,
    open: bool,
}

impl App for Notes {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Note(text) => self.note = text,
            Msg::Letter => return Task::type_text("a"),
            Msg::Close => self.open = false,
            Msg::Other => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut rows = vec![button(cx, "other", "Other").on_press(Msg::Other)];
        if self.open {
            rows.push(
                column(
                    cx,
                    "card",
                    Space::Sm,
                    [text_input(cx, "note", "Note", self.note.clone())
                        .build()
                        .on_input(Msg::Note)],
                )
                .on_press_outside(Msg::Close),
            );
        }
        if cx.focused().is_some_and(|focused| focused.takes_text) {
            rows.push(button(cx, "key", "a").on_press(Msg::Letter).keeps_focus());
        }
        column(cx, "root", Space::Md, rows)
    }
}

#[test]
fn a_key_typing_into_the_popup_is_not_a_press_outside_it() {
    let mut ui = Harness::new(Notes {
        note: String::new(),
        open: true,
    })
    .size(320, 320);
    ui.click("note").unwrap();
    ui.click("key").unwrap();
    ui.click("key").unwrap();
    assert_eq!(ui.app().note, "aa");
    assert!(ui.app().open, "the keys type for the field inside the card");
    ui.click("other").unwrap();
    assert!(!ui.app().open, "a press on anything else closes it");
}
