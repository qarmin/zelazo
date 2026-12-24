//! `chord_field`: while it records, the keys go to it and not to the shortcuts of the window or to the next control.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ChordInput, ChordState, button, chord_field, column};

#[derive(Clone, Debug)]
enum Msg {
    Chord(ChordInput),
    Save,
}

#[derive(Default)]
struct Settings {
    chord: ChordState,
    saves: usize,
}

impl App for Settings {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Chord(input) => drop(self.chord.apply(input)),
            Msg::Save => self.saves += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                chord_field(cx, "chord", "Save", &self.chord, Msg::Chord),
                button(cx, "other", "Other").on_press(Msg::Save),
            ],
        )
        .on_shortcut(|key, modifiers| (key == Key::Char('s') && modifiers.ctrl).then_some(Msg::Save))
    }
}

#[test]
fn a_shortcut_of_the_window_is_recorded_and_not_carried_out() {
    let mut h = Harness::new(Settings::default()).size(400, 200);
    assert_eq!(h.text("chord-word").as_deref(), Some("None"));
    h.click("chord").unwrap();
    h.frame().unwrap();
    assert_eq!(h.text("chord-word").as_deref(), Some("Press the keys"));
    h.press_key(Key::Char('s'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().saves, 0);
    assert_eq!(h.app().chord.chord(), "Ctrl+S".parse().ok());
    h.press_key(Key::Char('s'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().saves, 1, "it records only once");
    h.click("chord-clear").unwrap();
    assert_eq!(h.app().chord, ChordState::default());
    h.assert_clean();
}

#[test]
fn enter_starts_and_tab_leaves_with_the_shortcut_as_it_was() {
    let mut h = Harness::new(Settings {
        chord: ChordState::new("F5".parse().ok()),
        saves: 0,
    })
    .size(400, 200);
    h.focus("chord").unwrap();
    h.key(Key::Enter).unwrap();
    assert!(h.app().chord.is_recording());
    h.key(Key::Tab).unwrap();
    h.frame().unwrap();
    assert!(!h.app().chord.is_recording());
    assert_eq!(h.app().chord.chord(), "F5".parse().ok());
}

/// A shortcut declared after the field in the tree.
struct WithFooter(Settings);

impl App for WithFooter {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.0.update(msg)
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let footer = button(cx, "save", "Save now")
            .on_press(Msg::Save)
            .on_shortcut(|key, modifiers| (key == Key::Char('s') && modifiers.ctrl).then_some(Msg::Save));
        column(
            cx,
            "page",
            Space::Md,
            [chord_field(cx, "chord", "Save", &self.0.chord, Msg::Chord), footer],
        )
    }
}

#[test]
fn a_shortcut_that_stands_after_the_field_is_recorded_too() {
    let mut h = Harness::new(WithFooter(Settings::default())).size(400, 200);
    h.click("chord").unwrap();
    h.press_key(Key::Char('s'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().0.saves, 0);
    assert_eq!(h.app().0.chord.chord(), "Ctrl+S".parse().ok());
}
