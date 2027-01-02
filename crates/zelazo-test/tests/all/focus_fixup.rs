//! A control that goes disabled or hidden while it has the focus loses it. Tab goes on from its place.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, label, link, virtual_list};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Down,
    Hide,
}

struct Counter {
    value: u32,
    shown: bool,
}

impl App for Counter {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Down => self.value = self.value.saturating_sub(1),
            Msg::Hide => self.shown = false,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut children = vec![button(cx, "down", "Down").disabled(self.value == 0).on_press(Msg::Down)];
        if self.shown {
            children.push(button(cx, "hide", "Hide").on_press(Msg::Hide));
        }
        column(cx, "root", Space::Md, children)
    }
}

fn focus(h: &Harness<Counter>) -> Option<String> {
    h.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned())
}

#[test]
fn a_button_that_disables_itself_drops_the_focus() {
    let mut h = Harness::new(Counter { value: 1, shown: true }).size(300, 200);
    h.focus("down").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().value, 0);
    assert_eq!(focus(&h), None);
}

#[test]
fn a_focused_node_that_leaves_the_view_drops_the_focus() {
    let mut h = Harness::new(Counter { value: 1, shown: true }).size(300, 200);
    h.focus("hide").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.tree().unwrap();
    assert_eq!(focus(&h), None);
}

/// Rows with a button each, remembered or not, and a button of pages below them.
struct Rows {
    left: Vec<u32>,
    memo: bool,
    page: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum RowMsg {
    Remove(u32),
    Turn,
}

impl App for Rows {
    type Msg = RowMsg;

    fn update(&mut self, msg: RowMsg) -> Task<RowMsg> {
        match msg {
            RowMsg::Remove(id) => self.left.retain(|left| *left != id),
            RowMsg::Turn => self.page += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<RowMsg> {
        let rows = self.left.iter().map(|&id| {
            let shown = || {
                let remove = button(cx, format!("remove-{id}"), "Remove").on_press(RowMsg::Remove(id));
                column(
                    cx,
                    &format!("row-{id}"),
                    Space::Sm,
                    [label(&format!("name-{id}"), "Row"), remove],
                )
            };
            if self.memo {
                cx.memo(&format!("row-{id}"), &id, shown)
            } else {
                shown()
            }
        });
        let next = button(cx, "next", "Next")
            .disabled(self.page == 1)
            .on_press(RowMsg::Turn);
        let last = button(cx, "last", "Last").on_press(RowMsg::Turn);
        column(cx, "root", Space::Md, [column(cx, "rows", Space::Sm, rows), next, last])
    }
}

fn focus_after(h: &mut Harness<Rows>, focus: &str, keys: &[(Key, Modifiers)]) -> String {
    h.focus(focus).expect("a node to focus");
    for (key, modifiers) in keys {
        h.press_key(*key, *modifiers).expect("a key taken");
        h.tree().expect("a frame");
    }
    let focus = &h.runtime().ui().focus;
    focus.as_ref().map_or_else(String::new, ToString::to_string)
}

fn rows(memo: bool) -> Harness<Rows> {
    let left = vec![0, 1, 2, 3];
    Harness::new(Rows { left, memo, page: 0 }).size(400, 400)
}

const ENTER: (Key, Modifiers) = (Key::Enter, Modifiers::NONE);
const TAB: (Key, Modifiers) = (Key::Tab, Modifiers::NONE);
const BACK: (Key, Modifiers) = (Key::Tab, Modifiers::SHIFT);

#[test]
fn tab_goes_on_from_the_place_of_a_row_that_was_removed() {
    for memo in [false, true] {
        assert_eq!(focus_after(&mut rows(memo), "remove-1", &[ENTER]), "", "memo {memo}");
        let mut on = rows(memo);
        assert_eq!(focus_after(&mut on, "remove-1", &[ENTER, TAB]), "remove-2");
        assert_eq!(focus_after(&mut on, "remove-2", &[ENTER, BACK]), "remove-0");
        assert_eq!(focus_after(&mut on, "remove-0", &[ENTER, TAB]), "remove-3", "the first");
        assert_eq!(focus_after(&mut on, "remove-3", &[ENTER, TAB]), "next", "the only one");
    }
}

#[test]
fn the_place_outlives_the_nodes_it_was_told_by() {
    let mut h = rows(true);
    assert_eq!(focus_after(&mut h, "remove-2", &[ENTER]), "");
    h.send(RowMsg::Remove(1));
    h.tree().unwrap();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(h.runtime().ui().focus.as_ref().unwrap().as_str(), "remove-3");
}

#[test]
fn tab_goes_on_from_a_button_that_was_disabled_under_the_focus() {
    assert_eq!(focus_after(&mut rows(false), "next", &[ENTER, TAB]), "last");
    assert_eq!(focus_after(&mut rows(false), "next", &[ENTER, BACK]), "remove-3");
}

#[test]
fn tab_goes_on_from_what_was_pressed_and_cannot_take_the_focus() {
    let mut h = rows(false);
    assert_eq!(focus_after(&mut h, "remove-0", &[TAB]), "remove-1");
    h.click("name-2").unwrap();
    assert_eq!(h.runtime().ui().focus, None);
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(h.runtime().ui().focus.as_ref().unwrap().as_str(), "remove-2");
}

struct Long;

impl App for Long {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let list = virtual_list(cx, "list", "List", 1000, 20.0)
            .height(200.0)
            .build(|index| link(&format!("open-{index}"), format!("Open {index}"), ()));
        column(
            cx,
            "page",
            Space::Md,
            [
                button(cx, "before", "Before").on_press(()),
                list,
                button(cx, "after", "After").on_press(()),
            ],
        )
    }
}

fn scrolled(h: &Harness<Long>) -> f64 {
    let scroll = &h.runtime().ui().scroll;
    scroll.get(&"list".into()).map_or(0.0, |at| at.y)
}

#[test]
fn a_focused_row_scrolled_far_away_does_not_pull_the_list_back() {
    let mut h = Harness::new(Long).size(300, 320);
    h.focus("open-5").unwrap();
    h.frame().unwrap();
    h.scroll("list", 0.0, 4000.0).unwrap();
    h.frame().unwrap();
    assert_eq!(scrolled(&h), 4000.0);
    h.scroll("list", 0.0, -4000.0).unwrap();
    h.frame().unwrap();
    assert_eq!(scrolled(&h), 0.0);
    h.scroll("list", 0.0, 4000.0).unwrap();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.frame().unwrap();
    let focus = h.runtime().ui().focus.as_ref().map(ToString::to_string);
    let row = focus.as_deref().and_then(|key| key.strip_prefix("open-"));
    let row: usize = row
        .unwrap_or_else(|| panic!("a row of the list, not {focus:?}"))
        .parse()
        .unwrap();
    assert!(
        (195..=211).contains(&row),
        "Tab goes on among the rows in sight, not at {row}"
    );
    assert!((scrolled(&h) - 4000.0).abs() <= 60.0, "{}", scrolled(&h));
}
