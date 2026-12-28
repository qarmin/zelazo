//! Letters typed where nothing takes them go into the search field of the page.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{ElementExt, button, column, context_menu, dialog, text_input};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Over {
    Nothing,
    Dialog,
    DialogWithField,
    Menu,
}

#[derive(Clone, Debug)]
enum Msg {
    Search(String),
    Note(String),
    Slash,
    Pressed,
}

struct Page {
    search: String,
    note: String,
    slashes: u32,
    presses: u32,
    over: Over,
    disabled: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Search(text) => self.search = text,
            Msg::Note(text) => self.note = text,
            Msg::Slash => self.slashes += 1,
            Msg::Pressed => self.presses += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let field = |key: &str, text: &str, msg: fn(String) -> Msg| {
            text_input(cx, key, key, text.to_owned())
                .disabled(self.disabled)
                .build()
                .on_input(msg)
        };
        let search = field("search", &self.search, Msg::Search).focused_by_typing();
        let over = match self.over {
            Over::Nothing => None,
            Over::Dialog => Some(dialog(
                cx,
                "ask",
                "Ask",
                [button(cx, "yes", "Yes").on_press(Msg::Pressed)],
            )),
            Over::DialogWithField => {
                let inside = field("inside", &self.note, Msg::Note).focused_by_typing();
                let yes = button(cx, "yes", "Yes").on_press(Msg::Pressed);
                Some(dialog(cx, "ask", "Ask", [inside, yes]))
            }
            Over::Menu => Some(context_menu(
                cx,
                "menu",
                (50.0, 50.0),
                ["Open"],
                |_| Msg::Pressed,
                Msg::Pressed,
            )),
        };
        column(
            cx,
            "page",
            Space::Md,
            [
                search,
                field("note", &self.note, Msg::Note),
                button(cx, "go", "Go").on_press(Msg::Pressed),
            ],
        )
        .with_children(over)
        .on_shortcut(|key, _| (key == Key::Char('/')).then_some(Msg::Slash))
    }
}

fn page(over: Over) -> Harness<Page> {
    page_with(over, false)
}

fn page_with(over: Over, disabled: bool) -> Harness<Page> {
    Harness::new(Page {
        search: "ab".to_owned(),
        note: String::new(),
        slashes: 0,
        presses: 0,
        over,
        disabled,
    })
    .size(400, 300)
}

fn focus(h: &Harness<Page>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str)
}

#[test]
fn a_letter_nobody_takes_goes_after_the_text_of_the_search_field() {
    for from in [None, Some("go")] {
        let mut h = page(Over::Nothing);
        if let Some(from) = from {
            h.focus(from).unwrap();
        }
        assert!(matches!(h.key(Key::Char('ł')).unwrap(), KeyOutcome::Edited));
        h.press_key(Key::Char('C'), Modifiers::SHIFT).unwrap();
        assert_eq!(
            (h.app().search.as_str(), focus(&h)),
            ("abłC", Some("search")),
            "{from:?}"
        );
        h.assert_clean();
    }
}

#[test]
fn letters_that_somebody_takes_and_keys_that_are_no_letters_stay_where_they_go() {
    let mut h = page(Over::Nothing);
    h.focus("note").unwrap();
    h.key(Key::Char('x')).unwrap();
    assert_eq!((h.app().search.as_str(), h.app().note.as_str()), ("ab", "x"));
    h.focus("go").unwrap();
    h.key(Key::Char('/')).unwrap();
    h.key(Key::Space).unwrap();
    h.key(Key::Backspace).unwrap();
    h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap();
    h.press_key(Key::Char('x'), Modifiers::ALT).unwrap();
    assert_eq!((h.app().slashes, h.app().presses), (1, 1));
    assert_eq!((h.app().search.as_str(), focus(&h)), ("ab", Some("go")));
}

#[test]
fn a_dialog_and_a_menu_keep_the_letters_from_the_page() {
    for over in [Over::Dialog, Over::Menu] {
        let mut h = page(over);
        if over == Over::Dialog {
            h.focus("yes").unwrap();
        }
        h.key(Key::Char('x')).unwrap();
        assert_eq!(h.app().search, "ab", "{over:?}");
    }
    let mut h = page(Over::DialogWithField);
    h.focus("yes").unwrap();
    h.key(Key::Char('x')).unwrap();
    assert_eq!((h.app().search.as_str(), h.app().note.as_str()), ("ab", "x"));
    assert_eq!(focus(&h), Some("inside"));
}

#[test]
fn a_disabled_field_takes_none_and_tab_still_stops_at_an_enabled_one() {
    let mut h = page(Over::Nothing);
    h.key(Key::Tab).unwrap();
    assert_eq!(focus(&h), Some("search"));
    let mut h = page_with(Over::Nothing, true);
    h.focus("go").unwrap();
    h.key(Key::Char('x')).unwrap();
    assert_eq!((h.app().search.as_str(), focus(&h)), ("ab", Some("go")));
}
