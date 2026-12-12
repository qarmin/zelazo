//! A drag of the pointer scrolls the box under it when the harness is told that drags scroll (a touch screen).
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::button;

#[derive(Default)]
struct Rows {
    pressed: Vec<usize>,
}

impl App for Rows {
    type Msg = usize;

    fn update(&mut self, row: usize) -> Task<usize> {
        self.pressed.push(row);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let row = |index: usize| {
            button(cx, &format!("row_{index}"), format!("Row {index}"))
                .on_press(index)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(200.0),
                        height: Dimension::Px(40.0),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
        };
        Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(120.0),
                },
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .with_children((0..20).map(row))
    }
}

fn offset(ui: &Harness<Rows>) -> f64 {
    ui.runtime()
        .ui()
        .scroll
        .get(&"list".into())
        .map_or(0.0, |offset| offset.y)
}

#[test]
fn a_drag_scrolls_the_list_and_clicks_nothing_while_a_tap_still_clicks() {
    let mut ui = Harness::new(Rows::default()).size(240, 160).drag_scrolls(true);
    ui.drag(Selector::Point(100.0, 100.0), Selector::Point(100.0, 40.0))
        .unwrap();
    assert_eq!(offset(&ui), 60.0, "the content follows the finger");
    assert_eq!(ui.app().pressed, Vec::<usize>::new(), "a pan is not a click");

    ui.advance(100);
    ui.press_down(Selector::Point(100.0, 110.0)).unwrap();
    ui.drag_to(100.0, 106.0).unwrap();
    ui.release(Selector::Point(100.0, 106.0)).unwrap();
    assert_eq!(offset(&ui), 60.0, "a finger that barely moved did not pan");
    assert_eq!(
        ui.app().pressed,
        [4],
        "row 4 is under the finger after the pan: (110 + 60) / 40"
    );

    ui.drag(Selector::Point(100.0, 20.0), Selector::Point(100.0, 400.0))
        .unwrap();
    assert_eq!(offset(&ui), 0.0, "the list stops at its start");
    ui.drag(Selector::Point(100.0, 100.0), Selector::Point(100.0, -2000.0))
        .unwrap();
    assert_eq!(offset(&ui), 680.0, "and at its end: 20 rows of 40 in a box of 120");
    ui.assert_clean();
}

#[test]
fn without_the_setting_a_drag_is_only_a_press_that_left_its_node() {
    let mut ui = Harness::new(Rows::default()).size(240, 160);
    ui.drag(Selector::Point(100.0, 100.0), Selector::Point(100.0, 40.0))
        .unwrap();
    assert_eq!(offset(&ui), 0.0);
    assert_eq!(ui.app().pressed, Vec::<usize>::new());
}
