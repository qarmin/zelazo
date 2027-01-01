//! A number dragged, stepped by keys and typed over: what the pointer, the focus and the selection do together.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, TextCursor, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{NumberInput, NumberSpec, NumberState, button, column, drag_value};

struct Panel {
    width: NumberState,
    height: NumberState,
    spec: NumberSpec,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Width(NumberInput),
    Height(NumberInput),
    Nothing,
}

impl App for Panel {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Width(input) => drop(self.width.apply(input, &self.spec)),
            Msg::Height(input) => drop(self.height.apply(input, &self.spec)),
            Msg::Nothing => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                Element::container("row")
                    .child(drag_value(cx, "w", "Width", &self.width, &self.spec).build(Msg::Width)),
                drag_value(cx, "h", "Height", &self.height, &self.spec).build(Msg::Height),
                button(cx, "other", "Other").on_press(Msg::Nothing),
            ],
        )
    }
}

fn panel() -> Harness<Panel> {
    Harness::new(Panel {
        width: NumberState::new(12.5),
        height: NumberState::new(40.0),
        spec: NumberSpec::new(0.0..=100.0).step(0.5).speed(0.5).suffix(" mm"),
    })
    .size(300, 200)
}

fn focus(h: &Harness<Panel>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str)
}

fn typed(h: &mut Harness<Panel>, text: &str) {
    for character in text.chars() {
        h.key(Key::Char(character)).expect("a key");
    }
}

#[test]
fn a_sideways_drag_changes_the_number_and_is_no_click() {
    let mut h = panel();
    let at = h.rect("w").unwrap().center();
    h.press_down((at.x, at.y)).unwrap();
    for step in 1..=20 {
        h.drag_to(at.x + step as f32, at.y).unwrap();
    }
    assert!(h.app().width.is_dragging());
    h.release((at.x + 20.0, at.y)).unwrap();
    assert_eq!(h.app().width.value, 22.5);
    assert_eq!(h.app().width.draft(), None, "the release opened nothing");
    assert_eq!(h.text("w-text").as_deref(), Some("22.5 mm"));
    h.drag("w", (at.x - 200.0, at.y)).unwrap();
    assert_eq!(h.app().width.value, 0.0, "past the window's edge, one move");
    h.assert_clean();
}

#[test]
fn a_click_opens_the_number_selected_so_typing_replaces_it() {
    let mut h = panel();
    h.click("w").unwrap();
    h.frame().unwrap();
    assert_eq!(focus(&h), Some("w"));
    let cursor = h.runtime().ui().text.get(&"w".into()).copied();
    assert_eq!(cursor, Some(TextCursor { caret: 4, anchor: 0 }));
    assert!(h.rect("w-selection").unwrap().width > 0.0, "the selection shows");
    typed(&mut h, "7,5");
    assert_eq!(h.app().width.draft(), Some("7,5"));
    assert_eq!(h.app().width.value, 12.5, "not taken yet");
    h.key(Key::Enter).unwrap();
    assert_eq!((h.app().width.value, h.app().width.draft()), (7.5, None));
    assert_eq!(focus(&h), Some("w"), "the keys still go to the number");
    h.key(Key::Up).unwrap();
    assert_eq!(h.app().width.value, 8.0);
    h.assert_clean();
}

#[test]
fn a_number_opened_again_is_selected_again_and_a_typed_digit_starts_a_new_one() {
    let mut h = panel();
    h.focus("w").unwrap();
    for digits in ["25", "30"] {
        h.key(Key::Enter).unwrap();
        h.frame().unwrap();
        typed(&mut h, digits);
        h.key(Key::Enter).unwrap();
    }
    assert_eq!(h.app().width.value, 30.0);
    h.key(Key::Enter).unwrap();
    h.key(Key::Home).unwrap();
    h.key(Key::Escape).unwrap();
    typed(&mut h, "64");
    h.frame().unwrap();
    assert_eq!(
        h.app().width.draft(),
        Some("64"),
        "the caret stands after the first digit"
    );
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().width.value, 64.0);
    h.assert_clean();
}

#[test]
fn leaving_the_field_takes_the_number_and_escape_does_not() {
    let mut h = panel();
    h.click("w").unwrap();
    typed(&mut h, "33");
    h.key(Key::Tab).unwrap();
    assert_eq!((h.app().width.value, h.app().width.draft()), (33.0, None));
    assert_eq!(focus(&h), Some("h"));
    typed(&mut h, "44");
    h.click("other").unwrap();
    assert_eq!((h.app().height.value, h.app().height.draft()), (44.0, None));
    h.click("h").unwrap();
    typed(&mut h, "55");
    h.key(Key::Escape).unwrap();
    assert_eq!((h.app().height.value, h.app().height.draft()), (44.0, None));
    h.click("h").unwrap();
    typed(&mut h, "x");
    assert!(h.state("h").unwrap().invalid);
    h.click("other").unwrap();
    assert_eq!(h.app().height.value, 44.0, "what is no number changes nothing");
    h.assert_clean();
}

#[test]
fn an_open_number_keeps_its_box_and_its_place_in_it() {
    for scale in [1.0, 1.5] {
        let mut h = panel().scale(scale);
        for key in ["w", "h"] {
            let (rect, text) = (h.rect(key).unwrap(), h.rect(&*format!("{key}-text")).unwrap());
            h.click(key).unwrap();
            h.frame().unwrap();
            assert_eq!(h.rect(key).unwrap(), rect, "{key}");
            let open = h.rect(&*format!("{key}-text")).unwrap();
            let middle = |x: f32, width: f32| x + width / 2.0;
            let moved = (middle(open.x, open.width) - middle(text.x, text.width)).abs();
            assert!(moved <= 1.0, "{key} at scale {scale}: the middle moved by {moved}");
        }
        h.assert_clean();
    }
}

#[test]
fn a_shortcut_on_a_number_is_not_typed_into_it() {
    let mut h = panel();
    h.focus("w").unwrap();
    h.press_key(Key::Char('5'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().width.draft(), None);
}

#[test]
fn a_number_opened_and_left_without_typing_keeps_the_digits_it_does_not_show() {
    for value in [0.001, 0.125, 99.999] {
        let mut panel = Panel {
            width: NumberState::new(value),
            height: NumberState::new(40.0),
            spec: NumberSpec::new(0.0..=100.0).step(0.5),
        };
        assert_eq!(panel.width.apply(NumberInput::Edit, &panel.spec), None);
        assert_eq!(
            panel.width.apply(NumberInput::Commit, &panel.spec),
            None,
            "no change is told"
        );
        let mut h = Harness::new(panel).size(300, 200);
        h.click("w").unwrap();
        h.key(Key::Tab).unwrap();
        h.press_key(
            Key::Tab,
            Modifiers {
                shift: true,
                ..Modifiers::NONE
            },
        )
        .unwrap();
        h.key(Key::Enter).unwrap();
        h.click("other").unwrap();
        assert_eq!(h.app().width.value.to_bits(), value.to_bits());
        h.assert_clean();
    }
}

#[test]
fn typing_after_tab_replaces_the_number_and_the_last_digit_before_the_next_tab_counts() {
    let mut h = panel();
    h.focus("other").unwrap();
    h.focus("w").unwrap();
    h.key(Key::Tab).unwrap();
    // No frame between the keys: they came in one batch.
    typed(&mut h, "64");
    h.key(Key::Tab).unwrap();
    assert_eq!((h.app().height.value, h.app().height.draft()), (64.0, None));
    assert_eq!(focus(&h), Some("other"));
}
