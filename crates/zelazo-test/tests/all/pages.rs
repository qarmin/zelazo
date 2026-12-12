//! A box that turns pages (`Element::drag_pages`): a quick release goes on to the next page the way it moves, a slow
//! one back to the nearest page, as a pager of screens on a touch device.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::button;

const PAGE: f32 = 300.0;

struct Pager {
    pressed: Vec<usize>,
}

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

impl App for Pager {
    type Msg = usize;

    fn update(&mut self, page: usize) -> Task<usize> {
        self.pressed.push(page);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let page = |index: usize| {
            Element::container(format!("page_{index}"))
                .layout(LayoutStyle {
                    size: px(PAGE, 100.0),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .child(button(cx, &format!("go_{index}"), format!("Page {index}")).on_press(index))
        };
        Element::container("pager")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                size: px(PAGE, 100.0),
                overflow_x: Overflow::ScrollHidden,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children((0..4).map(page))
            .drag_pages(PAGE)
    }
}

fn harness() -> Harness<Pager> {
    Harness::new(Pager { pressed: Vec::new() }).size(320, 120)
}

fn offset(ui: &Harness<Pager>) -> f64 {
    ui.runtime()
        .ui()
        .scroll
        .get(&"pager".into())
        .map_or(0.0, |offset| offset.x)
}

/// Lets the glide after a release run out and gives how long it took.
fn rest(ui: &mut Harness<Pager>) -> u64 {
    let mut ms = 0;
    while ui.gliding() {
        ui.advance(16);
        ms += 16;
        assert!(ms < 2000, "the page comes to rest");
    }
    ms
}

fn flick(ui: &mut Harness<Pager>, from: f32, to: f32) {
    ui.flick(Selector::Point(from, 50.0), Selector::Point(to, 50.0), 80)
        .expect("a flick over the pager");
}

#[test]
fn a_quick_release_turns_one_page_the_way_it_moves() {
    let mut ui = harness();
    flick(&mut ui, 250.0, 150.0);
    assert_eq!(offset(&ui), 100.0, "the content followed the finger");
    let took = rest(&mut ui);
    assert_eq!(offset(&ui), 300.0, "not further, however fast");
    assert!(took <= 320, "{took} ms");
    flick(&mut ui, 250.0, 150.0);
    rest(&mut ui);
    assert_eq!(offset(&ui), 600.0);
    flick(&mut ui, 100.0, 160.0);
    rest(&mut ui);
    assert_eq!(offset(&ui), 300.0, "back the way the finger went");
    ui.advance(200);
    ui.click(Selector::Point(40.0, 50.0)).unwrap();
    assert_eq!(ui.app().pressed, [1], "a tap still presses what the page shows");
    ui.assert_clean();
}

#[test]
fn a_slow_release_rests_on_the_nearest_page() {
    let mut ui = harness();
    ui.drag(Selector::Point(250.0, 50.0), Selector::Point(140.0, 50.0))
        .unwrap();
    assert_eq!(offset(&ui), 110.0);
    rest(&mut ui);
    assert_eq!(offset(&ui), 0.0, "less than half a page goes back");
    ui.drag(Selector::Point(280.0, 50.0), Selector::Point(100.0, 50.0))
        .unwrap();
    rest(&mut ui);
    assert_eq!(offset(&ui), 300.0, "more than half a page goes on");
    ui.assert_clean();
}
