//! The menu of a text field: what it offers, what it does to the field, and the key that opens it.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, HarnessError, Selector};
use zelazo_widgets::{ElementExt, TextMenuInput, TextMenuState, column, text_input, text_menu, with_text_menu};

#[derive(Clone, Debug)]
enum Msg {
    Name(String),
    Secret(String),
    Menu(TextMenuInput),
}

#[derive(Default)]
struct Form {
    name: String,
    secret: String,
    locked: bool,
    menu: TextMenuState,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(text) => self.name = text,
            Msg::Secret(text) => self.secret = text,
            Msg::Menu(input) => return self.menu.apply(input),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let name = text_input(cx, "name", "Name", self.name.clone())
            .read_only(self.locked)
            .build()
            .on_input(Msg::Name);
        let secret = text_input(cx, "secret", "Secret", self.secret.clone())
            .masked(true)
            .build()
            .on_input(Msg::Secret);
        column(
            cx,
            "root",
            Space::Md,
            [with_text_menu(name, Msg::Menu), with_text_menu(secret, Msg::Menu)],
        )
        .with_children(text_menu(cx, "menu", &self.menu, Msg::Menu))
    }
}

const CUT: &str = "menu-item-0";
const COPY: &str = "menu-item-1";
const PASTE: &str = "menu-item-2";
const SELECT_ALL: &str = "menu-item-3";

fn form(form: Form) -> Harness<Form> {
    Harness::new(form).size(400, 400)
}

fn named(name: &str) -> Harness<Form> {
    form(Form {
        name: name.to_owned(),
        secret: "hunter2".to_owned(),
        ..Form::default()
    })
}

/// The labels that can be picked now.
fn offered(h: &mut Harness<Form>) -> Result<Vec<&'static str>, HarnessError> {
    let tree = h.tree()?;
    let on = |key: &str| {
        tree.nodes
            .iter()
            .any(|node| node.key.as_str() == key && !node.state.disabled)
    };
    Ok([(CUT, "cut"), (COPY, "copy"), (PASTE, "paste"), (SELECT_ALL, "all")]
        .into_iter()
        .filter(|(key, _)| on(key))
        .map(|(_, name)| name)
        .collect())
}

#[test]
fn a_selected_word_is_cut_from_the_menu_and_pasted_back() {
    let mut h = named("one two");
    let text = h.rect("name-text").unwrap();
    h.click_times(Selector::Point(text.right() - 1.0, text.y + 5.0), 2)
        .unwrap();
    h.context_click("name").unwrap();
    assert_eq!(
        offered(&mut h).unwrap(),
        ["cut", "copy", "paste", "all"],
        "the click kept the selection"
    );
    h.click(CUT).unwrap();
    assert_eq!(h.app().name, "one ");
    assert_eq!(h.clipboard().as_deref(), Some("two"));
    assert!(h.app().menu.open.is_none());
    h.context_click("name").unwrap();
    assert_eq!(offered(&mut h).unwrap(), ["paste", "all"], "nothing is selected now");
    h.click(PASTE).unwrap();
    assert_eq!(h.app().name, "one two");
    h.type_text("name", "!").unwrap();
    assert_eq!(h.app().name, "one two!", "the field has the focus and its caret");
    h.assert_clean();
}

#[test]
fn the_menu_opens_where_the_pointer_is_and_a_press_outside_closes_it() {
    let mut h = named("one");
    let field = h.rect("name").unwrap();
    h.context_click(Selector::Point(field.x + 30.0, field.y + 10.0))
        .unwrap();
    let menu = h.rect("menu").unwrap();
    assert_eq!((menu.x, menu.y), (field.x + 30.0, field.y + 10.0));
    h.click(Selector::Point(390.0, 390.0)).unwrap();
    assert!(h.app().menu.open.is_none());
}

#[test]
fn a_password_and_a_read_only_field_offer_less() {
    let mut h = named("one");
    h.context_click("secret").unwrap();
    h.click(SELECT_ALL).unwrap();
    h.context_click("secret").unwrap();
    assert_eq!(
        offered(&mut h).unwrap(),
        ["paste", "all"],
        "a password stays in its field"
    );
    let mut h = form(Form {
        name: "fixed".to_owned(),
        locked: true,
        ..Form::default()
    });
    h.context_click("name").unwrap();
    h.click(SELECT_ALL).unwrap();
    h.context_click("name").unwrap();
    assert_eq!(offered(&mut h).unwrap(), ["copy", "all"]);
    let mut empty = form(Form::default());
    empty.context_click("name").unwrap();
    assert_eq!(offered(&mut empty).unwrap(), ["paste"]);
}

#[test]
fn the_menu_key_and_shift_f10_open_the_menu_at_the_caret_and_the_keys_pick_from_it() {
    for (key, modifiers) in [(Key::ContextMenu, Modifiers::NONE), (Key::F(10), Modifiers::SHIFT)] {
        let mut h = named("one two");
        h.key(Key::Tab).unwrap();
        h.key(Key::End).unwrap();
        let caret = h.rect("name-caret").unwrap();
        h.press_key(key, modifiers).unwrap();
        let menu = h.rect("menu").unwrap();
        assert_eq!((menu.x, menu.y), (caret.x, caret.bottom()));
        h.key(Key::Down).unwrap();
        h.key(Key::Escape).unwrap();
        assert!(h.app().menu.open.is_none());
        assert_eq!(
            h.runtime().ui().focus.as_ref().map(ToString::to_string).as_deref(),
            Some("name")
        );
        h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
        h.press_key(key, modifiers).unwrap();
        h.key(Key::Down).unwrap();
        assert_eq!(
            offered(&mut h).unwrap(),
            ["cut", "copy", "paste", "all"],
            "the keys are in the menu, the selection in the field"
        );
        assert!(h.rect("name-selection").is_ok(), "what the menu acts on stays in sight");
        h.key(Key::Enter).unwrap();
        assert_eq!(h.app().name, "");
        assert_eq!(h.clipboard().as_deref(), Some("one two"));
    }
}
