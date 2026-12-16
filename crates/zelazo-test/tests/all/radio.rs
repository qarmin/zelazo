use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{column, label, radio_group};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Size(usize),
}

#[derive(Default)]
struct Form {
    size: Option<usize>,
    locked: bool,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let Msg::Size(index) = msg;
        self.size = Some(index);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let chosen = label("chosen", format!("{:?}", self.size));
        let sizes = radio_group(cx, "size", "Size", ["Small", "Medium", "Large"], self.size)
            .disabled(self.locked)
            .on_select(Msg::Size);
        column(cx, "root", Space::Md, [sizes, chosen])
    }
}

#[test]
fn clicking_an_option_chooses_it_and_only_it() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    assert_eq!(h.click("size-2").unwrap(), Some(Msg::Size(2)));
    assert_eq!(h.text("chosen").as_deref(), Some("Some(2)"));
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let on: Vec<bool> = (0..3)
        .map(|index| h.state(format!("size-{index}").as_str()).unwrap().checked == Some(zelazo_ir::CheckState::On))
        .collect();
    assert_eq!(on, [false, false, true]);
}

#[test]
fn the_arrows_on_a_focused_option_choose_its_neighbours_and_stop_at_the_ends() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    h.focus("size-0").unwrap();
    for (key, expected) in [
        (Key::Down, KeyOutcome::Message(Msg::Size(1))),
        (Key::Right, KeyOutcome::Message(Msg::Size(2))),
        (Key::Down, KeyOutcome::Ignored),
        (Key::Up, KeyOutcome::Message(Msg::Size(1))),
        (Key::Left, KeyOutcome::Message(Msg::Size(0))),
        (Key::Left, KeyOutcome::Ignored),
    ] {
        assert_eq!(h.press_key(key, Modifiers::NONE).unwrap(), expected, "{key:?}");
    }
    assert_eq!(
        h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("size-0")
    );
}

#[test]
fn space_chooses_the_focused_option_and_tab_goes_through_the_options() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    h.focus("size-1").unwrap();
    assert_eq!(
        h.press_key(Key::Space, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Size(1))
    );
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(
        h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("size-2")
    );
}

#[test]
fn a_disabled_group_takes_neither_clicks_nor_focus() {
    let mut h = Harness::new(Form {
        size: Some(0),
        locked: true,
    })
    .size(300, 200);
    assert!(!h.is_enabled("size-1").unwrap());
    h.click("size-1").unwrap_err();
    assert!(h.focus("size-1").is_err());
    assert_eq!(h.text("chosen").as_deref(), Some("Some(0)"));
}

#[test]
fn home_and_end_choose_the_first_and_the_last_option() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    h.focus("size-1").unwrap();
    assert_eq!(
        h.press_key(Key::End, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Size(2))
    );
    assert_eq!(
        h.press_key(Key::Home, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Size(0))
    );
    assert_eq!(h.press_key(Key::Home, Modifiers::NONE).unwrap(), KeyOutcome::Ignored);
}
