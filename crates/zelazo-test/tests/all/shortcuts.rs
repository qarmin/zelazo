//! Shortcuts of the window: a key offered to the nodes that listen for them before the focused node hears it.
use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{ElementExt, button, column, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Picture,
    Save,
    Help,
    DialogHelp,
    Typed(String),
    Pressed,
    OpenDialog,
}

#[derive(Default)]
struct Editor {
    seen: Vec<Msg>,
    text: String,
    dialog: bool,
}

impl App for Editor {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match &msg {
            Msg::Typed(text) => self.text.clone_from(text),
            Msg::OpenDialog => self.dialog = true,
            _ => {}
        }
        self.seen.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let dialog = self.dialog.then(|| {
            column(cx, "dialog", Space::Md, [button(cx, "ok", "Ok").on_press(Msg::Pressed)])
                .on_shortcut(|key, _| (key == Key::F(1)).then_some(Msg::DialogHelp))
        });
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Name", &self.text).build().on_input(Msg::Typed),
                button(cx, "open", "Open").on_press(Msg::OpenDialog),
            ],
        )
        .with_children(dialog)
        .on_shortcut(|key, modifiers| match (key, modifiers.ctrl) {
            (Key::PrintScreen, _) => Some(Msg::Picture),
            (Key::Char('s'), true) => Some(Msg::Save),
            (Key::F(1), _) => Some(Msg::Help),
            _ => None,
        })
    }
}

#[test]
fn a_shortcut_is_heard_whatever_has_focus_and_other_keys_go_where_they_went() {
    let mut ui = Harness::new(Editor::default()).size(320, 240);
    assert_eq!(ui.key(Key::PrintScreen).unwrap(), KeyOutcome::Message(Msg::Picture));
    assert_eq!(ui.key(Key::Insert).unwrap(), KeyOutcome::Ignored);

    ui.type_text("name", "as").unwrap();
    assert_eq!(ui.app().text, "as", "plain characters are still typed");
    assert_eq!(
        ui.press_key(Key::Char('s'), Modifiers::CTRL).unwrap(),
        KeyOutcome::Message(Msg::Save)
    );
    assert_eq!(ui.app().text, "as", "the shortcut did not reach the field");
    assert_eq!(ui.key(Key::PrintScreen).unwrap(), KeyOutcome::Message(Msg::Picture));
    assert_eq!(ui.key(Key::Backspace).unwrap(), KeyOutcome::Edited);
    assert_eq!(ui.app().text, "a");
    ui.assert_clean();
}

#[test]
fn of_two_listeners_the_later_in_the_tree_is_asked_first_and_the_other_gets_what_it_leaves() {
    let mut ui = Harness::new(Editor::default()).size(320, 240);
    assert_eq!(ui.key(Key::F(1)).unwrap(), KeyOutcome::Message(Msg::Help));
    ui.click("open").unwrap();
    assert_eq!(ui.key(Key::F(1)).unwrap(), KeyOutcome::Message(Msg::DialogHelp));
    assert_eq!(ui.key(Key::PrintScreen).unwrap(), KeyOutcome::Message(Msg::Picture));
    assert_eq!(
        ui.app().seen,
        [Msg::Help, Msg::OpenDialog, Msg::DialogHelp, Msg::Picture]
    );
}

#[test]
fn a_node_that_only_listens_for_shortcuts_is_not_something_to_press_hover_or_tab_to() {
    let mut ui = Harness::new(Editor::default()).size(320, 240);
    let tree = ui.tree().unwrap();
    let root = tree.nodes.iter().find(|node| node.key.as_str() == "root").unwrap();
    assert!(!root.interactive && !root.focusable);
    let before = ui.png().unwrap();
    ui.hover("root").unwrap();
    assert_eq!(
        ui.png().unwrap(),
        before,
        "the root does not light up under the pointer"
    );
    assert_eq!(ui.key(Key::Tab).unwrap(), KeyOutcome::FocusMoved("name".into()));
    assert_eq!(ui.key(Key::Tab).unwrap(), KeyOutcome::FocusMoved("open".into()));
    assert_eq!(
        ui.key(Key::Tab).unwrap(),
        KeyOutcome::FocusMoved("name".into()),
        "the focus goes round the controls only"
    );
}

/// A window shortcut, a modal dialog with one of its own, and a jog button that runs while a key is held.
#[derive(Default)]
struct Machine {
    seen: Vec<Msg>,
    dialog: bool,
}

impl App for Machine {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if msg == Msg::OpenDialog {
            self.dialog = true;
        }
        self.seen.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let dialog = self.dialog.then(|| {
            zelazo_widgets::dialog(
                cx,
                "confirm",
                "Confirm",
                [button(cx, "ok", "Ok").on_press(Msg::Pressed)],
            )
            .on_shortcut(|key, _| (key == Key::F(1)).then_some(Msg::DialogHelp))
        });
        let jog = button(cx, "jog", "Jog")
            .build()
            .on_key(|key, _| (key == Key::Char('j')).then_some(Msg::Typed("down".into())))
            .on_key_up(|key, _| (key == Key::Char('j')).then_some(Msg::Typed("up".into())));
        column(
            cx,
            "root",
            Space::Md,
            [jog, button(cx, "open", "Open").on_press(Msg::OpenDialog)],
        )
        .with_children(dialog)
        .on_shortcut(|key, _| match key {
            Key::PrintScreen => Some(Msg::Picture),
            Key::F(1) => Some(Msg::Help),
            _ => None,
        })
        .on_key_up(|_, _| Some(Msg::Save))
    }
}

#[test]
fn a_modal_dialog_hides_the_shortcuts_of_what_lies_under_it_and_keeps_its_own() {
    let mut ui = Harness::new(Machine::default()).size(320, 240);
    assert_eq!(ui.key(Key::PrintScreen).unwrap(), KeyOutcome::Message(Msg::Picture));
    ui.click("open").unwrap();
    assert_eq!(
        ui.key(Key::PrintScreen).unwrap(),
        KeyOutcome::Ignored,
        "the root lies under the dialog"
    );
    assert_eq!(ui.key(Key::F(1)).unwrap(), KeyOutcome::Message(Msg::DialogHelp));
    ui.assert_clean();
}

#[test]
fn a_key_let_go_reaches_only_the_node_that_got_its_press() {
    let mut ui = Harness::new(Machine::default()).size(320, 240);
    ui.focus("jog").unwrap();
    assert_eq!(
        ui.key(Key::Char('j')).unwrap(),
        KeyOutcome::Message(Msg::Typed("down".into()))
    );
    ui.focus("open").unwrap();
    assert_eq!(
        ui.release_key(Key::Char('j'), Modifiers::NONE).unwrap(),
        Some(Msg::Typed("up".into())),
        "the jog hears its release though the focus moved on"
    );
    assert_eq!(
        ui.release_key(Key::Char('j'), Modifiers::NONE).unwrap(),
        None,
        "a key not held is let go of nothing"
    );

    assert_eq!(ui.key(Key::PrintScreen).unwrap(), KeyOutcome::Message(Msg::Picture));
    assert_eq!(
        ui.release_key(Key::PrintScreen, Modifiers::NONE).unwrap(),
        Some(Msg::Save),
        "the node whose shortcut took the press hears the release through its own on_key_up"
    );
    assert_eq!(ui.key(Key::Char('x')).unwrap(), KeyOutcome::Ignored);
    assert_eq!(
        ui.release_key(Key::Char('x'), Modifiers::NONE).unwrap(),
        None,
        "the focused button took the press without listening for releases, and no ancestor hears it"
    );
    ui.assert_clean();
}

#[test]
fn alt_and_logo_shortcuts_are_heard_and_type_nothing() {
    #[derive(Default)]
    struct Keys(Vec<(char, Modifiers)>);
    impl App for Keys {
        type Msg = (char, Modifiers);
        fn update(&mut self, msg: Self::Msg) -> Task<Self::Msg> {
            self.0.push(msg);
            Task::none()
        }
        fn view(&self, cx: &ViewCx) -> Element<Self::Msg> {
            column(
                cx,
                "root",
                Space::Md,
                [text_input(cx, "name", "Name", "")
                    .build()
                    .on_input(|_| ('?', Modifiers::NONE))],
            )
            .on_shortcut(|key, modifiers| match key {
                Key::Char(letter) if modifiers.is_command() => Some((letter, modifiers)),
                _ => None,
            })
        }
    }
    let mut ui = Harness::new(Keys::default()).size(320, 240);
    ui.click("name").unwrap();
    assert_eq!(
        ui.press_key(Key::Char('d'), Modifiers::ALT).unwrap(),
        KeyOutcome::Message(('d', Modifiers::ALT))
    );
    assert_eq!(
        ui.press_key(Key::Char('e'), Modifiers::META).unwrap(),
        KeyOutcome::Message(('e', Modifiers::META))
    );
    assert_eq!(ui.app().0.len(), 2, "nothing was typed into the field");
    ui.assert_clean();
}
