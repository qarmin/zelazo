//! What is kept from the last view and the last frame follows everything it was made from.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Role, Style, WritingDirection};
use zelazo_test::Harness;
use zelazo_widgets::{column, label, row};

/// A box under the pointer that begins to hear a press.
struct Lit(bool);

impl App for Lit {
    type Msg = bool;

    fn update(&mut self, pressable: bool) -> Task<bool> {
        self.0 = pressable;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let node = Element::new("box", Role::Group)
            .named("Box")
            .width(100.0)
            .height(50.0)
            .style(Style {
                fill: Some("color.accent".into()),
                ..Style::default()
            })
            .on_pointer_down(|_| false);
        Element::container("root").child(if self.0 { node.on_press(true) } else { node })
    }
}

#[test]
fn a_node_that_begins_to_hear_a_press_lights_under_a_resting_pointer() {
    let mut h = Harness::new(Lit(false)).size(200, 200);
    h.hover((20.0, 20.0)).unwrap();
    h.frame().unwrap();
    h.send(true);
    h.frame().unwrap();
    h.assert_clean();
}

struct Turned(WritingDirection);

impl App for Turned {
    type Msg = WritingDirection;

    fn update(&mut self, direction: WritingDirection) -> Task<WritingDirection> {
        self.0 = direction;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<WritingDirection> {
        cx.directed(self.0, |cx| {
            let words = || row(cx, "words", Space::Md, [label("first", "One"), label("second", "Two")]);
            column(cx, "root", Space::Md, [cx.memo("words", &(), words)])
        })
    }
}

#[test]
fn a_remembered_row_turns_with_its_direction() {
    let mut h = Harness::new(Turned(WritingDirection::Ltr)).size(200, 200);
    h.frame().unwrap();
    h.send(WritingDirection::Rtl);
    h.frame().unwrap();
    assert!(h.rect("first").unwrap().x > h.rect("second").unwrap().x);
}
