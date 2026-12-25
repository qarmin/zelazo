//! A button in a color that opens a picker over the page.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_theme::Color;
use zelazo_widgets::{ColorButtonInput, ColorButtonState, PALETTE, button, color_button, column};

#[derive(Clone, Debug)]
enum Msg {
    Color(ColorButtonInput),
    Other,
}

struct Form {
    color: ColorButtonState,
    others: u32,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Color(input) => drop(self.color.apply(input)),
            Msg::Other => self.others += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                button(cx, "other", "Other").on_press(Msg::Other),
                color_button(cx, "c", "Accent", &self.color, Msg::Color),
            ],
        )
    }
}

fn form(size: (u32, u32)) -> Harness<Form> {
    Harness::new(Form {
        color: ColorButtonState::new(Color::rgb(1, 2, 3)),
        others: 0,
    })
    .size(size.0, size.1)
}

fn focus(h: &Harness<Form>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str)
}

#[test]
fn the_button_opens_a_picker_that_stays_while_colors_are_tried_and_a_press_outside_closes_it() {
    let mut h = form((420, 640));
    h.click("c-button").unwrap();
    let (button, picker) = (h.rect("c-button").unwrap(), h.rect("c-picker").unwrap());
    assert_eq!((picker.x, picker.y), (button.x, button.bottom() + 4.0));
    h.click("c-picker-swatch-4").unwrap();
    assert_eq!(h.app().color.color(), PALETTE[4]);
    assert!(h.app().color.open);
    h.click(Selector::Point(410.0, 630.0)).unwrap();
    assert!(!h.app().color.open);
    h.assert_clean();
}

#[test]
fn a_press_on_the_button_closes_an_open_picker() {
    let mut h = form((420, 640));
    h.click("c-button").unwrap();
    h.click("c-button").unwrap();
    assert!(!h.app().color.open);
}

#[test]
fn escape_closes_the_picker_and_gives_the_focus_back_to_the_button() {
    let mut h = form((420, 640));
    h.focus("c-button").unwrap();
    h.key(Key::Enter).unwrap();
    assert!(h.app().color.open);
    h.key(Key::Tab).unwrap();
    assert!(focus(&h).unwrap().starts_with("c-picker"), "Tab goes into the picker");
    h.key(Key::Escape).unwrap();
    h.tree().unwrap();
    assert_eq!((h.app().color.open, focus(&h)), (false, Some("c-button")));
    h.focus("other").unwrap();
    h.tree().unwrap();
    assert_eq!(focus(&h), Some("other"), "the button does not take the focus again");
}

#[test]
fn a_press_on_another_control_keeps_the_focus_there() {
    let mut h = form((420, 640));
    h.click("c-button").unwrap();
    h.focus("c-picker-palette").unwrap();
    h.click("other").unwrap();
    h.tree().unwrap();
    assert_eq!(
        (h.app().color.open, h.app().others, focus(&h)),
        (false, 1, Some("other"))
    );
}

#[test]
fn a_picker_taller_than_the_window_is_cut_to_the_room_and_scrolls() {
    let mut h = form((420, 260));
    h.click("c-button").unwrap();
    let picker = h.rect("c-picker").unwrap();
    assert!(picker.bottom() <= 260.0, "{picker:?}");
    h.scroll("c-picker", 0.0, 60.0).unwrap();
    assert_eq!(h.runtime().ui().scroll.get(&"c-picker".into()).unwrap().y, 60.0);
}

#[test]
fn a_press_on_what_hears_nothing_in_the_picker_leaves_it_open() {
    let mut h = form((420, 640));
    h.click("c-button").unwrap();
    let (picker, label) = (h.rect("c-picker").unwrap(), h.rect("c-picker-channel-0-label").unwrap());
    for (x, y) in [(picker.x + 3.0, picker.y + 3.0), (label.x + 4.0, label.y + 4.0)] {
        h.click(Selector::Point(x, y)).unwrap();
        assert!(h.app().color.open, "at {x}, {y}");
    }
    h.assert_clean();
}
