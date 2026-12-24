use std::ops::RangeInclusive;

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{SpinBoxState, SpinInput, spin_box};

const RANGE: RangeInclusive<i64> = 0..=20;

struct Copies(SpinBoxState);

impl App for Copies {
    type Msg = SpinInput;

    fn update(&mut self, input: SpinInput) -> Task<SpinInput> {
        self.0.apply(input, &RANGE, 5);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<SpinInput> {
        Element::container("root").child(spin_box(cx, "n", "Copies", &self.0, RANGE).build(|input| input))
    }
}

#[test]
fn buttons_keys_and_typing_change_the_value_within_its_range() {
    let mut h = Harness::new(Copies(SpinBoxState::new(10))).size(300, 100);
    h.click("n-up").unwrap();
    assert_eq!(h.app().0.value, 15);
    h.focus("n-field").unwrap();
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    assert_eq!(h.app().0.value, 20);
    assert!(!h.is_enabled("n-up").unwrap(), "at the top of the range");
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    assert_eq!(h.app().0.value, 2, "a draft in range is the value at once");
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    assert_eq!((h.app().0.value, h.app().0.text.as_str()), (2, ""));
    assert!(h.state("n-field").unwrap().invalid, "an empty draft is not a value");
    h.type_text("n-field", "7").unwrap();
    assert_eq!(h.app().0.value, 7);
    assert!(!h.state("n-field").unwrap().invalid);
    h.click("n-down").unwrap();
    assert_eq!((h.app().0.value, h.text("n-field").as_deref()), (2, Some("2")));
    h.assert_clean();
}

#[test]
fn a_number_or_a_text_set_outright_replaces_the_value() {
    let mut h = Harness::new(Copies(SpinBoxState::new(10))).size(300, 100);
    h.set_value("n-field", 7.4).unwrap();
    assert_eq!((h.app().0.value, h.text("n-field").as_deref()), (7, Some("7")));
    h.set_value("n-field", 1e300).unwrap();
    assert_eq!(h.app().0.value, 20, "the end of the range");
    h.set_value("n-field", "13").unwrap();
    assert_eq!((h.app().0.value, h.text("n-field").as_deref()), (13, Some("13")));
    h.assert_clean();
}

#[test]
fn a_draft_left_behind_becomes_a_value() {
    for (typed, value) in [
        ("", 10),
        ("x", 10),
        ("-3", 0),
        ("700", 20),
        ("99999999999999999999", 20),
        ("07", 7),
    ] {
        let mut h = Harness::new(Copies(SpinBoxState::new(10))).size(300, 100);
        h.set_value("n-field", typed).unwrap();
        h.key(Key::Tab).unwrap();
        assert_eq!(
            (h.app().0.value, h.text("n-field").as_deref()),
            (value, Some(value.to_string().as_str())),
            "{typed:?}"
        );
        assert!(!h.state("n-field").unwrap().invalid);
        h.set_value("n-field", typed).unwrap();
        h.focus("n-field").unwrap();
        h.key(Key::Enter).unwrap();
        assert_eq!(h.text("n-field"), Some(value.to_string()), "Enter does the same");
        h.assert_clean();
    }
}

#[test]
fn a_held_button_goes_on_stepping_and_stops_at_the_end() {
    let mut h = Harness::new(Copies(SpinBoxState::new(0))).size(300, 100);
    h.press_down("n-up").unwrap();
    h.advance(550);
    assert_eq!(h.app().0.value, 5, "the hold is the first step");
    h.advance(100);
    assert_eq!(h.app().0.value, 15);
    h.advance(2000);
    assert_eq!(h.app().0.value, 20);
    h.release("n-field").unwrap();
    assert_eq!(h.app().0.value, 20, "the release is no step");
    h.assert_clean();
}

#[test]
fn page_keys_take_ten_steps() {
    let mut h = Harness::new(Copies(SpinBoxState::new(3))).size(300, 100);
    h.focus("n-field").unwrap();
    h.key(Key::PageUp).unwrap();
    assert_eq!(h.app().0.value, 20);
    h.key(Key::PageDown).unwrap();
    assert_eq!(h.app().0.value, 0);
    h.assert_clean();
}
