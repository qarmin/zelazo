use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, text_input};

#[derive(Default)]
struct Summary {
    changes: Vec<String>,
}

impl App for Summary {
    type Msg = String;

    fn update(&mut self, msg: String) -> Task<String> {
        self.changes.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        text_input(cx, "summary", "Summary", "Found 5 files")
            .read_only(true)
            .build()
            .on_input(|text| text)
    }
}

#[test]
fn a_read_only_field_selects_and_copies_but_does_not_change() {
    let mut h = Harness::new(Summary::default());
    h.type_text("summary", "x").unwrap();
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    assert!(h.app().changes.is_empty(), "{:?}", h.app().changes);
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    h.press_key(Key::End, Modifiers::SHIFT).unwrap();
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    assert_eq!(h.clipboard().as_deref(), Some("Found 5 files"));
    h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap();
    assert!(h.app().changes.is_empty(), "cut copies and leaves the text");
}
