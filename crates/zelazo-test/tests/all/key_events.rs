use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{ElementExt, button};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Key(Key, bool),
    Text(String),
    Other,
}

#[derive(Default)]
struct Pad {
    seen: Vec<Msg>,
}

impl App for Pad {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.seen.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let pad = Element::new("pad", Role::TextArea)
            .named("Pad")
            .on_key(|key, modifiers| (key != Key::Tab).then_some(Msg::Key(key, modifiers.ctrl)))
            .on_text(|text| Msg::Text(text.to_owned()));
        zelazo_widgets::column(
            cx,
            "page",
            zelazo_app::Space::Md,
            [button(cx, "other", "Other").on_press(Msg::Other), pad],
        )
    }
}

#[test]
fn a_focused_node_that_handles_keys_gets_them_instead_of_the_text_field_machinery() {
    let mut h = Harness::new(Pad::default());
    h.focus("pad").unwrap();
    assert_eq!(
        h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Message(Msg::Key(Key::Char('x'), true))
    );
    h.type_text("pad", "héllo").unwrap();
    assert_eq!(
        h.app().seen,
        [Msg::Key(Key::Char('x'), true), Msg::Text("héllo".to_owned())]
    );
    assert!(h.tree().unwrap().diagnostics.is_empty());
}

#[test]
fn a_key_the_handler_declines_keeps_its_default_meaning() {
    let mut h = Harness::new(Pad::default());
    h.focus("pad").unwrap();
    let outcome = h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert!(matches!(outcome, KeyOutcome::FocusMoved(_)), "{outcome:?}");
    assert_eq!(h.app().seen, []);
}

#[test]
fn keys_pressed_elsewhere_do_not_reach_the_handler() {
    let mut h = Harness::new(Pad::default());
    h.focus("other").unwrap();
    assert_eq!(
        h.press_key(Key::Enter, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Other)
    );
    assert_eq!(h.app().seen, [Msg::Other]);
}

#[derive(Default)]
struct Form {
    name: String,
}

impl App for Form {
    type Msg = String;

    fn update(&mut self, name: String) -> Task<String> {
        self.name = name;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        zelazo_widgets::text_input(cx, "name", "Name", &self.name)
            .build()
            .on_input(|text| text)
    }
}

#[test]
fn a_plain_text_field_copies_cuts_and_pastes_its_selection() {
    let mut h = Harness::new(Form::default());
    h.type_text("name", "one two").unwrap();
    assert_eq!(
        h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Ignored
    );
    h.press_key(
        Key::Left,
        Modifiers {
            shift: true,
            ctrl: true,
            ..Modifiers::NONE
        },
    )
    .unwrap();
    assert_eq!(
        h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Copied
    );
    assert_eq!(h.clipboard().as_deref(), Some("two"));
    assert_eq!(
        h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Edited
    );
    assert_eq!(h.app().name, "one ");
    h.set_clipboard("2");
    assert_eq!(
        h.press_key(Key::Char('v'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Edited
    );
    assert_eq!(h.app().name, "one 2");
    h.focus("name").unwrap();
    assert!(h.tree().unwrap().diagnostics.is_empty());
}

fn mark(h: &mut Harness<Form>, key: &str) -> Option<(f32, f32)> {
    let tree = h.tree().expect("a tree");
    tree.nodes
        .iter()
        .find(|node| node.key.as_str() == key)
        .map(|node| (node.rect.x, node.rect.width))
}

#[test]
fn a_focused_text_field_draws_its_caret_and_selection_where_the_text_is_shaped() {
    let mut h = Harness::new(Form::default());
    assert_eq!(mark(&mut h, "name-caret"), None, "no caret without focus");
    h.type_text("name", "Wii").unwrap();
    let (text_x, _) = mark(&mut h, "name-text").unwrap();
    let (end_x, caret_width) = mark(&mut h, "name-caret").unwrap();
    assert_eq!(caret_width, 1.0);
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    let (after_w, _) = mark(&mut h, "name-caret").unwrap();
    assert!(
        after_w - text_x > end_x - after_w,
        "W is wider than ii together: text {text_x}, after W {after_w}, end {end_x}"
    );
    assert_eq!(mark(&mut h, "name-selection"), None);
    h.press_key(Key::End, Modifiers::SHIFT).unwrap();
    let (selection_x, selection_width) = mark(&mut h, "name-selection").unwrap();
    assert!((selection_x - after_w).abs() <= 1.0 && (selection_width - (end_x - after_w)).abs() <= 1.0);
    h.assert_clean();
}

#[test]
fn a_click_at_a_point_in_a_text_field_places_the_caret_and_a_drag_selects() {
    let mut h = Harness::new(Form::default());
    h.type_text("name", "Wii").unwrap();
    let tree = h.tree().unwrap();
    let field = tree.nodes.iter().find(|node| node.key.as_str() == "name").unwrap();
    let (text_x, _) = mark(&mut h, "name-text").unwrap();
    let middle = field.rect.y + field.rect.height / 2.0;
    h.click((text_x + 1.0, middle)).unwrap();
    h.type_text("name", ">").unwrap();
    assert_eq!(h.app().name, ">Wii");
    h.drag((text_x - 3.0, middle), (text_x + 400.0, middle)).unwrap();
    assert_eq!(
        h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Edited
    );
    assert_eq!(h.clipboard().as_deref(), Some(">Wii"));
    assert_eq!(h.app().name, "");
    h.assert_clean();
}

#[test]
fn a_text_longer_than_its_field_scrolls_to_keep_the_caret_in_view() {
    let mut h = Harness::new(Form::default()).size(200, 100);
    h.type_text("name", &"long text ".repeat(8)).unwrap();
    let tree = h.tree().unwrap();
    let field = tree.nodes.iter().find(|node| node.key.as_str() == "name").unwrap().rect;
    let (caret_x, _) = mark(&mut h, "name-caret").unwrap();
    assert!(
        caret_x > field.x + field.width / 2.0 && caret_x < field.x + field.width,
        "caret {caret_x} in {}+{}",
        field.x,
        field.width
    );
    let text = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "name-text")
        .unwrap()
        .rect;
    assert!(
        text.height <= 20.0 && text.width > field.width,
        "the text stays on one line: {text:?}"
    );
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    let (home_x, _) = mark(&mut h, "name-caret").unwrap();
    let (text_x, _) = mark(&mut h, "name-text").unwrap();
    assert!(
        (home_x - text_x).abs() <= 1.0 && home_x > field.x,
        "caret {home_x}, text {text_x}"
    );
    h.assert_clean();
}

#[derive(Default)]
struct FormAndButton {
    form: Form,
}

impl App for FormAndButton {
    type Msg = String;

    fn update(&mut self, name: String) -> Task<String> {
        self.form.update(name)
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        zelazo_widgets::column(
            cx,
            "page",
            zelazo_app::Space::Md,
            [self.form.view(cx), button(cx, "ok", "OK").on_press(String::new())],
        )
    }
}

#[test]
fn a_field_that_loses_focus_shows_the_start_of_its_text_and_reveals_the_caret_when_focus_returns() {
    let mut h = Harness::new(FormAndButton::default()).size(200, 100);
    h.type_text("name", &"long text ".repeat(8)).unwrap();
    let field = h.rect("name").unwrap();
    let text_x = |h: &mut Harness<FormAndButton>| h.rect("name-text").unwrap().x;
    assert!(text_x(&mut h) < field.x, "scrolled to the caret at the end");
    h.focus("ok").unwrap();
    assert!(text_x(&mut h) > field.x, "back at the start without focus");
    h.focus("name").unwrap();
    let caret = h.rect("name-caret").unwrap();
    assert!(
        text_x(&mut h) < field.x && caret.x < field.x + field.width,
        "the caret kept its place at the end and shows again"
    );
    h.assert_clean();
}

#[test]
fn a_double_click_in_a_text_field_selects_the_word_and_a_triple_click_everything() {
    let mut h = Harness::new(Form::default());
    h.type_text("name", "one two").unwrap();
    let tree = h.tree().unwrap();
    let field = tree.nodes.iter().find(|node| node.key.as_str() == "name").unwrap().rect;
    let (text_x, _) = mark(&mut h, "name-text").unwrap();
    let point = (text_x + 4.0, field.y + field.height / 2.0);
    h.double_click(point).unwrap();
    assert_eq!(
        h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Copied
    );
    assert_eq!(h.clipboard().as_deref(), Some("one"));
    h.click_times(point, 3).unwrap();
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    assert_eq!(h.clipboard().as_deref(), Some("one two"));
}

struct Menu;

impl App for Menu {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let menu = Element::new("menu", Role::Menu)
            .named("Menu")
            .layer(zelazo_ir::Layer::Popup)
            .on_key(|key, _| (key == Key::Escape).then_some(Msg::Other));
        zelazo_widgets::column(
            cx,
            "page",
            zelazo_app::Space::Md,
            [
                button(cx, "other", "Other").on_press(Msg::Text("pressed".to_owned())),
                menu,
            ],
        )
    }
}

#[test]
fn an_open_popup_takes_the_keys_nothing_focused_inside_it_took() {
    let mut h = Harness::new(Menu);
    assert_eq!(
        h.press_key(Key::Escape, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Other),
        "nothing focused"
    );
    h.focus("other").unwrap();
    assert_eq!(
        h.press_key(Key::Escape, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Other),
        "focus outside the popup"
    );
    assert_eq!(
        h.press_key(Key::Enter, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Text("pressed".to_owned())),
        "a key the popup does not want keeps its meaning"
    );
}
