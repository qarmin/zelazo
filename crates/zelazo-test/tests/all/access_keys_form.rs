//! Access keys of any node: Alt and a letter press a button or a check box, a label hands the focus to its field, and of
//! two nodes with one letter none is pressed.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{
    ElementExt, MenuButtonInput, MenuButtonState, MenuItem, button, checkbox, column, dialog, label, menu_button,
    radio_group, slider, text_input,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    Volume(f64),
    Agree(bool),
    Save,
    Send,
    Close,
    More(MenuButtonInput),
    Size(usize),
}

#[derive(Default)]
struct Form {
    name: String,
    agreed: bool,
    more: MenuButtonState,
    asks: bool,
    log: Vec<Msg>,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match &msg {
            Msg::Name(name) => self.name.clone_from(name),
            Msg::Agree(agreed) => self.agreed = *agreed,
            Msg::More(input) => {
                self.more.apply(*input);
            }
            Msg::Close => self.asks = false,
            Msg::Volume(_) | Msg::Size(_) | Msg::Save | Msg::Send => {}
        }
        self.log.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let field = text_input(cx, "name", "Name", self.name.clone())
            .build()
            .on_input(Msg::Name);
        let items = [MenuItem::new("One"), MenuItem::new("Two").access_key('t')];
        let form = [
            label("name-label", "Full name").forward_focus("name").access_key('n'),
            field,
            slider("volume", "Volume", 0.5, 0.0..=1.0)
                .on_change(Msg::Volume)
                .access_key('v'),
            checkbox(cx, "agree", "I agree", self.agreed)
                .on_toggle(Msg::Agree)
                .access_key('a'),
            button(cx, "save", "Save").on_press(Msg::Save).access_key('s'),
            button(cx, "send", "Send").on_press(Msg::Send).access_key('S'),
            button(cx, "off", "Off")
                .disabled(true)
                .on_press(Msg::Save)
                .access_key('o'),
            menu_button(cx, "more", "More", items, self.more)
                .access_key('m')
                .on_input(Msg::More),
            label("size-label", "Paper").forward_focus("size").access_key('p'),
            radio_group(cx, "size", "Size", ["A4", "A5"], None)
                .on_select(Msg::Size)
                .access_key('z'),
        ];
        let asked = self.asks.then(|| {
            let close = button(cx, "close", "Send later").on_press(Msg::Close).access_key('s');
            dialog(cx, "ask", "Unsent", [close])
        });
        column(cx, "root", Space::Md, form.into_iter().chain(asked))
    }
}

fn alt(h: &mut Harness<Form>, letter: char) -> KeyOutcome<Msg> {
    h.press_key(Key::Char(letter), Modifiers::ALT).expect("a key press")
}

fn focus(h: &Harness<Form>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str)
}

fn form() -> Harness<Form> {
    Harness::new(Form::default()).size(500, 600)
}

#[test]
fn a_label_gives_its_field_the_focus_and_the_letter_is_not_typed() {
    let mut h = form();
    h.type_text("name", "Ada").unwrap();
    h.runtime_mut().blur();
    assert_eq!(alt(&mut h, 'n'), KeyOutcome::FocusMoved("name".into()));
    assert_eq!((focus(&h), h.app().name.as_str()), (Some("name"), "Ada"));
    h.key(Key::Char('B')).unwrap();
    assert_eq!(h.app().name, "B", "the text is selected, as after Tab");
    h.click("volume").unwrap();
    h.click("name-label").unwrap();
    assert_eq!(focus(&h), Some("name"), "a click on the label does the same");
    h.assert_clean();
}

#[test]
fn a_check_box_is_pressed_from_a_text_field_and_a_slider_only_gets_the_focus() {
    let mut h = form();
    h.focus("name").unwrap();
    assert_eq!(alt(&mut h, 'A'), KeyOutcome::Message(Msg::Agree(true)));
    assert_eq!((focus(&h), h.app().agreed), (Some("agree"), true));
    assert_eq!(alt(&mut h, 'v'), KeyOutcome::FocusMoved("volume".into()));
    assert_eq!(
        (focus(&h), h.app().log.len()),
        (Some("volume"), 1),
        "only the check box has spoken"
    );
    assert_eq!(alt(&mut h, 'o'), KeyOutcome::Ignored, "a disabled button");
    assert_eq!(
        h.press_key(Key::Char('a'), Modifiers::NONE).unwrap(),
        KeyOutcome::Ignored
    );
}

#[test]
fn two_buttons_with_one_letter_take_turns_in_the_focus_and_a_dialog_has_its_own() {
    let mut h = form();
    let seen: Vec<_> = (0..3)
        .map(|_| {
            alt(&mut h, 's');
            focus(&h).map(str::to_owned).expect("a focus")
        })
        .collect();
    assert_eq!(seen, ["save", "send", "save"]);
    assert_eq!(h.app().log, [], "none is pressed");
    let mut h = Harness::new(Form {
        asks: true,
        ..Form::default()
    })
    .size(500, 600);
    assert_eq!(
        alt(&mut h, 'n'),
        KeyOutcome::Ignored,
        "the page under a dialog is out of reach"
    );
    assert_eq!(alt(&mut h, 's'), KeyOutcome::Message(Msg::Close));
}

#[test]
fn the_button_of_a_menu_opens_it_as_enter_does_with_the_focus_on_the_first_item() {
    let mut h = form();
    alt(&mut h, 'm');
    assert!(h.app().more.open);
    assert_eq!(focus(&h), Some("more-menu-item-0"));
    assert_eq!(
        alt(&mut h, 't'),
        KeyOutcome::Message(Msg::More(MenuButtonInput::Pick(1)))
    );
    assert_eq!((h.app().more.open, focus(&h)), (false, Some("more-button")));
}

#[test]
fn a_widget_of_several_parts_gives_the_focus_to_its_first() {
    let mut h = form();
    assert_eq!(alt(&mut h, 'z'), KeyOutcome::FocusMoved("size-0".into()));
    assert_eq!(
        alt(&mut h, 'p'),
        KeyOutcome::FocusMoved("size-0".into()),
        "its label does the same"
    );
    assert_eq!(h.app().log, [], "and chooses nothing");
}

#[test]
fn the_tree_tells_the_letter_and_the_label_shows_it() {
    let mut h = form();
    let tree = h.tree().unwrap();
    let node = |key: &str| tree.nodes.iter().find(|node| node.key.as_str() == key).expect(key);
    assert_eq!(node("save").access_key, Some('s'));
    assert_eq!(node("name-label").access_key, Some('n'));
    assert_eq!(node("name").access_key, None);
    let underlined = |key: &str| {
        let node = h.runtime().node().find(&key.into()).expect(key);
        node.style.effects.text_decoration.underline_at
    };
    assert_eq!(underlined("name-label"), Some(5));
    assert_eq!(underlined("agree-label"), Some(2));
}
