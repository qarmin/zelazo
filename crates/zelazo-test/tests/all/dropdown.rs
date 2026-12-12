//! The dropdown and presses outside through the harness.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::Layer;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{DropdownInput, DropdownState, button, column, dropdown, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Size(DropdownInput),
    Other,
}

struct Order {
    size: DropdownState,
    others: u32,
}

const SIZES: [&str; 4] = ["Small", "Medium", "Large", "Huge"];

impl App for Order {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Size(input) => drop(self.size.apply(input)),
            Msg::Other => self.others += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let options: Vec<String> = SIZES.map(String::from).to_vec();
        column(
            cx,
            "page",
            Space::Md,
            [
                dropdown(cx, "size", "Size", &options, self.size, 200.0, Msg::Size),
                label("below", "Text under the dropdown"),
                button(cx, "other", "Other").on_press(Msg::Other),
            ],
        )
    }
}

fn harness() -> Harness<Order> {
    Harness::new(Order {
        size: DropdownState {
            open: false,
            selected: Some(1),
            ..DropdownState::default()
        },
        others: 0,
    })
    .size(400, 300)
}

#[test]
fn the_list_opens_over_the_content_and_a_press_on_an_option_picks_it() {
    let mut h = harness();
    assert_eq!(h.text("size-value").as_deref(), Some("Medium"));
    h.click("size-trigger").unwrap();
    assert!(h.app().size.open);
    let tree = h.tree().unwrap();
    let list = tree.nodes.iter().find(|n| n.key.as_str() == "size-list").unwrap();
    assert_eq!(list.layer, Layer::Popup);
    let below = tree.nodes.iter().find(|n| n.key.as_str() == "below").unwrap();
    let cover = below.covered_by.as_ref().map_or_default(|k| k.as_str().to_owned());
    assert!(
        cover.starts_with("size-"),
        "drawn over the text below, covered by {cover}"
    );
    let large = h.rect("size-option-2").unwrap();
    h.click(Selector::Point(large.x + 10.0, large.y + 5.0)).unwrap();
    assert_eq!((h.app().size.open, h.app().size.selected), (false, Some(2)));
    assert_eq!(h.text("size-value").as_deref(), Some("Large"));
    h.assert_clean();
}

#[test]
fn arrows_pick_while_closed_and_escape_or_a_press_outside_close_the_list() {
    let mut h = harness();
    h.focus("size-trigger").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().size.selected, Some(3));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert!(h.app().size.open);
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert!(!h.app().size.open);

    h.click("size-trigger").unwrap();
    h.click("other").unwrap();
    assert!(!h.app().size.open, "a press on another control closes the list");
    assert_eq!(h.app().others, 1, "and that control still gets its press");
    h.click("size-trigger").unwrap();
    assert_eq!(
        h.click(Selector::Point(380.0, 280.0)).unwrap(),
        None,
        "empty space has no message of its own"
    );
    assert!(!h.app().size.open, "a press on empty space closes it too");
}

#[test]
fn the_list_opens_under_the_trigger_or_over_it_near_the_bottom_of_the_window() {
    let mut h = harness();
    h.click("size-trigger").unwrap();
    let (trigger, list) = (h.rect("size-trigger").unwrap(), h.rect("size-list").unwrap());
    assert_eq!((list.x, list.y), (trigger.x, trigger.bottom() + 4.0), "under it");

    struct Low(DropdownState);
    impl App for Low {
        type Msg = DropdownInput;

        fn update(&mut self, input: DropdownInput) -> Task<DropdownInput> {
            self.0.apply(input);
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<DropdownInput> {
            let options: Vec<String> = SIZES.map(String::from).to_vec();
            let room = Element::container("room").layout(zelazo_ir::LayoutStyle {
                size: zelazo_ir::Size {
                    width: zelazo_ir::Dimension::Auto,
                    height: zelazo_ir::Dimension::Px(220.0),
                },
                shrink: 0.0,
                ..zelazo_ir::LayoutStyle::default()
            });
            column(
                cx,
                "page",
                Space::Md,
                [
                    room,
                    dropdown(cx, "size", "Size", &options, self.0, 200.0, |input| input),
                ],
            )
        }
    }
    let mut h = Harness::new(Low(DropdownState::default())).size(400, 300);
    h.click("size-trigger").unwrap();
    let (trigger, list) = (h.rect("size-trigger").unwrap(), h.rect("size-list").unwrap());
    assert_eq!(list.bottom(), trigger.y - 4.0, "over it: {list:?} {trigger:?}");
    assert!(list.y >= 0.0);
    h.assert_clean();
}

#[test]
fn the_option_under_the_pointer_shows_it() {
    let mut h = harness();
    h.click("size-trigger").unwrap();
    let large = h.rect("size-option-2").unwrap();
    h.hover(Selector::Point(large.x + 10.0, large.y + 5.0)).unwrap();
    h.frame().unwrap();
    let shown = |h: &Harness<Order>, key: &str| {
        h.runtime()
            .node()
            .find(&zelazo_ir::NodeKey::new(key))
            .and_then(|node| node.style.effects.shown)
    };
    assert_eq!(shown(&h, "size-option-2"), Some(zelazo_ir::Shown::Hovered));
    assert_eq!(shown(&h, "size-option-1"), None);
    h.assert_clean();
}

#[test]
fn a_long_list_is_cut_to_the_window_and_scrolls_to_the_option_pressed() {
    struct Long(DropdownState);
    impl App for Long {
        type Msg = DropdownInput;

        fn update(&mut self, input: DropdownInput) -> Task<DropdownInput> {
            self.0.apply(input);
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<DropdownInput> {
            let options: Vec<String> = (0..40).map(|index| format!("Option {index}")).collect();
            column(
                cx,
                "page",
                Space::Md,
                [dropdown(cx, "pick", "Pick", &options, self.0, 200.0, |input| input)],
            )
        }
    }
    let mut h = Harness::new(Long(DropdownState::default())).size(300, 300);
    h.click("pick-trigger").unwrap();
    let list = h.rect("pick-list").unwrap();
    assert!(list.bottom() <= 300.0, "cut to the window: {list:?}");
    h.scroll("pick-list", 0.0, 280.0).unwrap();
    let option = h.rect("pick-option-12").unwrap();
    assert!(
        option.y >= list.y && option.bottom() <= list.bottom(),
        "scrolled into view: {option:?}"
    );
    h.click(Selector::Point(option.x + 10.0, option.y + 5.0)).unwrap();
    assert_eq!(h.app().0.selected, Some(12));
    h.assert_clean();
}
