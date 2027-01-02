//! Access keys of widgets made of several buttons: tabs and the buttons of a dialog.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{
    DialogButton, DialogLabel, ElementExt, column, dialog, dialog_buttons_labeled, label, tabs, text_input,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Tab(usize),
    CloseTab(usize),
    Name(String),
    Answer(DialogButton),
}

#[derive(Default)]
struct Pages {
    tab: usize,
    asks: bool,
}

impl App for Pages {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Tab(tab) = msg {
            self.tab = tab;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let field = text_input(cx, "name", "Name", "").build().on_input(Msg::Name);
        let pages = tabs(cx, "pages", ["General", "Display", "About"], self.tab)
            .access_keys([Some('g'), None, Some('b')])
            .hints([None, None, Some("The version")])
            .on_select_closable(field, Msg::Tab, Msg::CloseTab);
        let asked = self.asks.then(|| {
            let buttons = [DialogButton::Save, DialogButton::Discard, DialogButton::Cancel]
                .map(|which| (which, Msg::Answer(which)));
            let row = dialog_buttons_labeled(cx, "ask", None, buttons, |which| match which {
                DialogButton::Save => DialogLabel::new("Zapisz").access_key('z'),
                DialogButton::Discard => DialogLabel::new("Nie zapisuj").access_key('N'),
                _ => "Anuluj".into(),
            });
            dialog(cx, "ask", "Zapisać zmiany?", [label("what", "notes.txt"), row])
        });
        column(cx, "root", Space::Md, [Some(pages), asked].into_iter().flatten())
    }
}

fn alt(h: &mut Harness<Pages>, letter: char) -> KeyOutcome<Msg> {
    h.press_key(Key::Char(letter), Modifiers::ALT).expect("a key press")
}

fn underlined(h: &Harness<Pages>, key: &str) -> Option<u32> {
    let node = h.runtime().node().find(&NodeKey::new(key)).expect(key);
    node.style.effects.text_decoration.underline_at
}

#[test]
fn a_letter_selects_a_tab_from_a_field_in_the_panel() {
    let mut h = Harness::new(Pages::default()).size(500, 300);
    h.focus("name").unwrap();
    assert_eq!(alt(&mut h, 'b'), KeyOutcome::Message(Msg::Tab(2)));
    assert_eq!(h.app().tab, 2);
    assert_eq!(alt(&mut h, 'd'), KeyOutcome::Ignored, "the tab without a letter");
    assert_eq!(alt(&mut h, 'G'), KeyOutcome::Message(Msg::Tab(0)));
    let marks = ["pages-tab-0-label", "pages-tab-1-label", "pages-tab-2-label"].map(|key| underlined(&h, key));
    assert_eq!(marks, [Some(0), None, Some(1)]);
    h.assert_clean();
}

#[test]
fn a_letter_answers_a_dialog_and_the_page_under_it_hears_none() {
    let mut h = Harness::new(Pages { tab: 0, asks: true }).size(500, 300);
    assert_eq!(alt(&mut h, 'b'), KeyOutcome::Ignored);
    assert_eq!(alt(&mut h, 'z'), KeyOutcome::Message(Msg::Answer(DialogButton::Save)));
    assert_eq!(
        alt(&mut h, 'n'),
        KeyOutcome::Message(Msg::Answer(DialogButton::Discard))
    );
    assert_eq!(alt(&mut h, 'a'), KeyOutcome::Ignored);
    assert_eq!(underlined(&h, "ask-save-label"), Some(0));
    assert_eq!(underlined(&h, "ask-cancel-label"), None);
    h.assert_clean();
}
