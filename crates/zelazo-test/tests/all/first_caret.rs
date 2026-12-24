//! Where the caret of a field stands that got the focus without a click: after its text, where typing goes, or with
//! the whole text selected when Tab went there or the view asked for it.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, TextCursor, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, column, text_area, text_input};

struct Form {
    name: String,
    note: String,
    renaming: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    Note(String),
    Rename,
    NewName(String),
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Note(note) => self.note = note,
            Msg::Rename => self.renaming = self.renaming.is_none().then(|| "report.txt".to_owned()),
            Msg::NewName(name) => self.renaming = Some(name),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let renamed = self.renaming.as_ref().map(|name| {
            cx.focus_on_show("rename");
            cx.select_on_show("rename");
            text_input(cx, "rename", "New name", name.clone())
                .build()
                .on_input(Msg::NewName)
        });
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
                text_area(cx, "note", "Note", self.note.clone())
                    .build()
                    .on_input(Msg::Note),
                button(cx, "start", "Rename").on_press(Msg::Rename),
            ]
            .into_iter()
            .chain(renamed),
        )
    }
}

fn form() -> Harness<Form> {
    Harness::new(Form {
        name: "za\u{17c}\u{f3}\u{142}\u{107}".to_owned(),
        note: "one\ntwo".to_owned(),
        renaming: None,
    })
    .size(320, 300)
}

fn caret(h: &Harness<Form>, key: &str) -> Option<TextCursor> {
    h.runtime().ui().text.get(&key.into()).copied()
}

#[test]
fn a_field_focused_by_the_application_shows_its_caret_where_typing_goes() {
    let mut h = form();
    h.focus("name").unwrap();
    h.frame().unwrap();
    let (text, shown) = (h.rect("name-text").unwrap(), h.rect("name-caret").unwrap());
    assert!((shown.x - text.right()).abs() <= 1.0, "{shown:?} after {text:?}");
    h.key(Key::Char('!')).unwrap();
    assert_eq!(h.app().name, "za\u{17c}\u{f3}\u{142}\u{107}!");
    h.assert_clean();
}

#[test]
fn tab_selects_the_text_of_a_field_and_leaves_a_text_area_alone() {
    let mut h = form();
    h.key(Key::Tab).unwrap();
    assert_eq!(caret(&h, "name"), Some(TextCursor { caret: 10, anchor: 0 }));
    h.key(Key::Tab).unwrap();
    assert_eq!(caret(&h, "note"), Some(TextCursor { caret: 7, anchor: 7 }));
    h.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
    h.key(Key::Char('A')).unwrap();
    assert_eq!(h.app().name, "A", "typing replaces what Tab selected");
    h.assert_clean();
}

#[test]
fn a_field_selected_on_show_is_selected_once_per_showing() {
    let mut h = form();
    for _ in 0..2 {
        h.click("start").unwrap();
        h.frame().unwrap();
        assert_eq!(caret(&h, "rename"), Some(TextCursor { caret: 10, anchor: 0 }));
        assert!(h.rect("rename-selection").unwrap().width > 0.0);
        h.key(Key::End).unwrap();
        h.key(Key::Char('x')).unwrap();
        h.frame().unwrap();
        assert_eq!(
            h.app().renaming.as_deref(),
            Some("report.txtx"),
            "the next builds leave the caret"
        );
        h.send(Msg::Rename);
        h.frame().unwrap();
        assert_eq!(caret(&h, "rename"), None);
    }
    h.assert_clean();
}
