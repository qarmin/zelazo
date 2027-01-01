//! Input method events of a window, driven through a `Session` the way winit drives it.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Edges, FlexDirection, InputMode, LayoutStyle};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, text_input};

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
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(10.0),
                gap: 10.0,
                ..LayoutStyle::default()
            })
            .child(button(cx, "other", "Other").on_press(String::new()))
            .child(
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(|name| name),
            )
    }
}

fn session() -> Session<Form> {
    Session::new(Server::new(Harness::new(Form::default()).size(320, 200).incremental()))
}

#[test]
fn the_input_method_is_wanted_only_while_a_text_field_has_focus_and_is_told_where_the_caret_is() {
    let mut session = session();
    assert_eq!(session.ime_area(), None);
    session.harness_mut().focus("other").unwrap();
    assert_eq!(session.ime_area(), None, "a button takes no text");

    session.harness_mut().type_text("name", "abc").unwrap();
    let field = session.harness_mut().rect("name").unwrap();
    let at_end = session.ime_area().expect("a caret");
    assert!(at_end.x > field.x && at_end.x < field.x + field.width, "{at_end:?}");
    assert!(at_end.y >= field.y && at_end.y + at_end.height <= field.y + field.height);

    session.ime_preedit("xyz", None);
    let composing = session.ime_area().unwrap();
    assert!(composing.x > at_end.x, "the caret follows the composed text");
    session.ime_preedit("xyz", Some((0, 0)));
    assert_eq!(session.ime_area().unwrap().x.to_bits(), at_end.x.to_bits());

    session.set_scale(2.0);
    let doubled = session.ime_area().unwrap();
    assert_eq!(
        doubled.x.to_bits(),
        (at_end.x * 2.0).to_bits(),
        "in pixels of the window"
    );
}

#[test]
fn composing_repaints_the_field_and_a_commit_types_the_text() {
    let mut session = session();
    session.harness_mut().type_text("name", "ab").unwrap();
    let plain = session.paint().unwrap().rgba.to_vec();

    session.ime_preedit("に", None);
    assert!(session.needs_frame());
    assert_eq!(session.harness().app().name, "ab");
    assert_ne!(session.paint().unwrap().rgba, plain.as_slice());
    assert_eq!(session.harness().text("name-text").as_deref(), Some("abに"));

    session.ime_preedit("", None);
    assert_eq!(
        session.paint().unwrap().rgba,
        plain.as_slice(),
        "a cancelled composition leaves no trace"
    );

    session.ime_preedit("に", None);
    session.ime_commit("日");
    assert_eq!(session.harness().app().name, "ab日");
    session.paint().unwrap();
    assert_eq!(session.harness().text("name-text").as_deref(), Some("ab日"));
    assert_eq!(session.counters.last_refusal, None);

    session.harness_mut().focus("other").unwrap();
    session.ime_commit("x");
    assert!(session.counters.last_refusal.is_some(), "nothing to type into");
    assert_eq!(session.harness().app().name, "ab日");
}

#[test]
fn the_active_segment_is_underlined_twice_as_thick_as_the_rest() {
    let mut session = session();
    session.harness_mut().type_text("name", "ab").unwrap();
    session.ime_preedit("にほん", Some((3, 6)));
    session.paint().unwrap();
    let whole = session.harness_mut().rect("name-composition").unwrap();
    let active = session.harness_mut().rect("name-composition-active").unwrap();
    assert_eq!((whole.height, active.height), (1.0, 2.0));
    assert!(
        active.x > whole.x && active.x + active.width < whole.x + whole.width,
        "{whole:?} {active:?}"
    );
    assert_eq!((active.y + active.height).to_bits(), (whole.y + whole.height).to_bits());

    session.ime_preedit("にほん", Some((3, 3)));
    session.paint().unwrap();
    assert!(
        session.harness_mut().rect("name-composition-active").is_err(),
        "a caret has no segment"
    );
}

#[test]
fn a_press_in_the_field_commits_the_composition_and_an_empty_commit_cancels_it() {
    let mut session = session();
    session.harness_mut().type_text("name", "ab").unwrap();
    session.ime_preedit("に", None);
    session.harness_mut().click("name").unwrap();
    assert_eq!(session.harness().app().name, "abに");
    assert_eq!(session.harness().runtime().ui().composition, None);

    session.ime_preedit("ほ", None);
    session.ime_commit("");
    assert_eq!(session.harness().runtime().ui().composition, None);
    assert_eq!(session.harness().app().name, "abに");
    session.harness_mut().focus("other").unwrap();
    session.ime_commit("");
    assert_eq!(
        session.counters.last_refusal, None,
        "an empty commit without a field is no error"
    );
}

#[test]
fn a_soft_keyboard_sees_the_text_with_the_composition_and_can_move_the_selection_and_edit_a_word_again() {
    let mut session = session();
    session.harness_mut().type_text("name", "zaż").unwrap();
    let field = session.harness_mut().ime_field().unwrap();
    assert_eq!((field.text.as_str(), field.composing.clone()), ("zaż", None));
    assert_eq!(field.selection, 4..4);

    session.ime_preedit("ół", None);
    let field = session.harness_mut().ime_field().unwrap();
    assert_eq!(field.text, "zażół");
    assert_eq!(field.composing, Some(4..8));
    assert_eq!(field.selection, 8..8);

    session.harness_mut().ime_select(0, 0).unwrap();
    let field = session.harness_mut().ime_field().unwrap();
    assert_eq!(
        (field.text.as_str(), field.composing, field.selection),
        ("zażół", None, 0..0)
    );
    assert_eq!(
        session.harness().app().name,
        "zażół",
        "selecting commits the composition"
    );

    session.harness_mut().ime_recompose(0, 8).unwrap();
    let field = session.harness_mut().ime_field().unwrap();
    assert_eq!((field.text.as_str(), field.composing), ("zażół", Some(0..8)));
    assert_eq!(session.harness().app().name, "", "the recomposed word left the value");
    session.ime_commit("gęślą");
    assert_eq!(session.harness().app().name, "gęślą");
}

struct Kinds;

impl App for Kinds {
    type Msg = String;

    fn update(&mut self, _: String) -> Task<String> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(
                text_input(cx, "pin", "Pin", String::new())
                    .build()
                    .input_mode(InputMode::Digits),
            )
            .child(text_input(cx, "secret", "Secret", String::new()).masked(true).build())
    }
}

#[test]
fn the_keyboard_is_told_what_a_field_is_for() {
    let mut session = Session::new(Server::new(Harness::new(Kinds).size(320, 200).incremental()));
    session.harness_mut().focus("pin").unwrap();
    let pin = session.harness_mut().ime_field().unwrap();
    assert_eq!((pin.mode, pin.field.as_str()), (InputMode::Digits, "pin"));
    session.harness_mut().focus("secret").unwrap();
    let secret = session.harness_mut().ime_field().unwrap();
    assert_eq!((secret.mode, secret.field.as_str()), (InputMode::Password, "secret"));
}

#[test]
fn a_window_that_loses_the_keyboard_keeps_what_was_being_composed() {
    let mut session = session();
    session.harness_mut().type_text("name", "ab").unwrap();
    session.ime_preedit("한", None);
    session.set_window_focused(false);
    assert_eq!(session.harness().app().name, "ab한");
    assert_eq!(session.harness().runtime().ui().composition, None);
    session.set_window_focused(true);
    session.paint().unwrap();
    assert_eq!(session.harness().text("name-text").as_deref(), Some("ab한"));
    assert_eq!(session.counters.last_refusal, None);
}

#[test]
fn an_empty_commit_between_two_clicks_leaves_them_a_double_click() {
    let mut session = session();
    session.harness_mut().type_text("name", "first second").unwrap();
    let text = session.harness_mut().rect("name-text").unwrap();
    session.pointer_moved(text.x + 5.0, text.y + 5.0);
    for at in [1000, 1100] {
        session.button(true, at);
        session.button(false, at + 20);
        session.ime_commit("");
    }
    let cursor = session.harness().runtime().ui().text[&"name".into()];
    assert_eq!((cursor.anchor, cursor.caret), (0, 5), "the word is selected");
}
