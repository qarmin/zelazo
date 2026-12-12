//! A press focuses what it lands on (or the node that one forwards focus to), as browsers, Qt and Slint do; a node
//! that `keeps_focus` leaves it where it is.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, button, column, text_input};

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
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Name", &self.name).build().on_input(|text| text),
                button(cx, "save", "Save").on_press(String::new()),
                button(cx, "key-a", "A").on_press("a".to_owned()).keeps_focus(),
                Element::container("row")
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(100.0),
                            height: Dimension::Px(30.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .forward_focus("save")
                    .on_press(String::new()),
            ],
        )
    }
}

fn centre(h: &mut Harness<Form>, key: &str) -> Selector {
    let rect = h.rect(key).expect("the node");
    Selector::Point(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

#[test]
fn a_button_takes_the_focus_when_the_pointer_goes_down_on_it() {
    let mut h = Harness::new(Form::default()).size(320, 240);
    h.focus("name").unwrap();
    let save = centre(&mut h, "save");
    h.press_down(save).unwrap();
    assert_eq!(h.runtime().ui().focus, Some("save".into()));
    assert!(!h.runtime().ui().focus_visible, "a press shows no focus ring");
    h.release(Selector::Point(300.0, 230.0)).unwrap();
    assert_eq!(h.runtime().ui().focus, Some("save".into()), "released elsewhere");
    h.assert_clean();
}

#[test]
fn a_key_that_keeps_the_focus_leaves_it_in_the_field_and_a_forwarding_row_hands_it_on() {
    let mut h = Harness::new(Form::default()).size(320, 240);
    h.focus("name").unwrap();
    let key = centre(&mut h, "key-a");
    h.press_down(key.clone()).unwrap();
    assert_eq!(h.runtime().ui().focus, Some("name".into()));
    h.release(key).unwrap();
    assert_eq!(h.runtime().ui().focus, Some("name".into()));

    let row = centre(&mut h, "row");
    h.press_down(row).unwrap();
    assert_eq!(h.runtime().ui().focus, Some("save".into()));
    h.assert_clean();
}
