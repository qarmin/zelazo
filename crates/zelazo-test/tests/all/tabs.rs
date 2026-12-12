use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{column, label, tabs};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Select(usize),
}

#[derive(Default)]
struct Pages {
    current: usize,
}

impl App for Pages {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let Msg::Select(index) = msg;
        self.current = index;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let body = label("body", format!("page {}", self.current));
        column(
            cx,
            "root",
            Space::Md,
            [tabs(cx, "pages", ["One", "Two", "Three"], self.current).on_select(body, Msg::Select)],
        )
    }
}

#[test]
fn clicking_a_tab_selects_it_and_swaps_the_panel_content() {
    let mut h = Harness::new(Pages::default()).size(400, 200);
    assert_eq!(h.click("pages-tab-2").unwrap(), Some(Msg::Select(2)));
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let selected: Vec<bool> = (0..3)
        .map(|i| {
            let key = format!("pages-tab-{i}");
            tree.nodes
                .iter()
                .find(|n| n.key.as_str() == key)
                .is_some_and(|n| n.state.selected)
        })
        .collect();
    assert_eq!(selected, [false, false, true]);
    assert!(tree.nodes.iter().any(|n| n.text.as_deref() == Some("page 2")));
}

#[test]
fn arrow_keys_on_a_focused_tab_select_its_neighbours_and_stop_at_the_ends() {
    let mut h = Harness::new(Pages::default()).size(400, 200);
    h.focus("pages-tab-0").unwrap();
    assert_eq!(
        h.press_key(Key::Right, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Select(1))
    );
    assert_eq!(
        h.press_key(Key::Right, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Select(2))
    );
    assert_eq!(h.press_key(Key::Right, Modifiers::NONE).unwrap(), KeyOutcome::Ignored);
    assert_eq!(
        h.press_key(Key::Left, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Select(1))
    );
}

#[test]
fn home_and_end_on_a_focused_tab_select_the_first_and_the_last() {
    let mut h = Harness::new(Pages::default()).size(400, 200);
    h.focus("pages-tab-1").unwrap();
    assert_eq!(
        h.press_key(Key::End, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Select(2))
    );
    assert_eq!(
        h.press_key(Key::Home, Modifiers::NONE).unwrap(),
        KeyOutcome::Message(Msg::Select(0))
    );
    assert_eq!(
        h.press_key(Key::Down, Modifiers::NONE).unwrap(),
        KeyOutcome::Ignored,
        "tabs lie across"
    );
}
