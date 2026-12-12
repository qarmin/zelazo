//! A text that changes and takes the room it took (a counter, a clock) costs no layout: the frame says so in
//! `kept.solved_nodes`, and is still the frame a layout from scratch gives (checked by the harness every frame).

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{FlexDirection, LayoutStyle};
use zelazo_test::Harness;
use zelazo_widgets::button;

struct Counters {
    count: u64,
}

impl App for Counters {
    type Msg = u64;

    fn update(&mut self, count: u64) -> Task<u64> {
        self.count = count;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<u64> {
        let column = LayoutStyle {
            direction: FlexDirection::Column,
            gap: 4.0,
            ..LayoutStyle::default()
        };
        Element::container("page")
            .layout(column)
            .child(Element::text("plain", format!("count {}", self.count)))
            .child(button(cx, "in-button", format!("press {}", self.count)).on_press(0))
            .child(Element::text("still", "a text that stays"))
    }
}

#[test]
fn a_counter_with_as_many_digits_solves_no_box_and_one_with_more_does() {
    let mut harness = Harness::new(Counters { count: 10 });
    harness.frame().unwrap();
    let width = |harness: &mut Harness<Counters>| harness.rect("in-button-label").unwrap().width;
    let narrow = width(&mut harness);

    // Digits are all as wide as each other in the bundled fonts.
    harness.send(11);
    let stats = harness.stats().unwrap();
    assert_eq!(
        stats.kept.changed_nodes, 3,
        "the text, the button named by its label, and the label"
    );
    assert_eq!(stats.kept.solved_nodes, 1, "only the root, which every frame solves");
    assert_eq!(width(&mut harness), narrow);
    assert_eq!(harness.text("plain").as_deref(), Some("count 11"));

    harness.send(100);
    let stats = harness.stats().unwrap();
    assert!(stats.kept.solved_nodes > 2, "{:?}", stats.kept);
    assert!(width(&mut harness) > narrow);

    harness.send(101);
    assert_eq!(harness.stats().unwrap().kept.solved_nodes, 1);
    harness.assert_clean();
}
