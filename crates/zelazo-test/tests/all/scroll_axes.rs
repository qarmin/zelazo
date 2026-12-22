//! A box scrolls only along the axes whose overflow is `Scroll` or `ScrollHidden`: content wider than a box that
//! clips it, or wider than a list that scrolls up and down, stays where layout put it under a drag, a flick and the
//! wheel, also when every drag scrolls (a touch screen).
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{Harness, Selector};

struct Page;

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

fn wide(key: &str) -> Element<()> {
    Element::text(key, "a caption far wider than the box around it").layout(LayoutStyle {
        size: px(600.0, 40.0),
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        let clipped = Element::container("clipped")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: px(150.0, 120.0),
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children((0..5).map(|row| wide(&format!("clipped_{row}"))));
        let list = Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: px(150.0, 120.0),
                overflow_y: Overflow::ScrollHidden,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .drag_scrolls(None)
            .with_children((0..10).map(|row| wide(&format!("row_{row}"))));
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                ..LayoutStyle::default()
            })
            .with_children([clipped, list])
    }
}

fn left_top(ui: &mut Harness<Page>, key: &str) -> Option<(f32, f32)> {
    let rect = ui.layout().ok()?.get(&key.into())?.rect;
    Some((rect.x, rect.y))
}

#[test]
fn a_box_that_only_clips_never_moves_under_a_drag_a_flick_or_the_wheel() {
    let mut ui = Harness::new(Page).size(320, 160).drag_scrolls(true);
    let before = left_top(&mut ui, "clipped_1");
    ui.drag(Selector::Point(120.0, 60.0), Selector::Point(20.0, 20.0))
        .unwrap();
    ui.flick(Selector::Point(120.0, 100.0), Selector::Point(10.0, 10.0), 50)
        .unwrap();
    ui.advance(2000);
    assert_eq!(
        ui.scroll_at(60.0, 60.0, 80.0, 80.0).unwrap(),
        None,
        "the wheel finds nothing to move"
    );
    assert_eq!(left_top(&mut ui, "clipped_1"), before);
    let range = ui.layout().unwrap().get(&"clipped".into()).unwrap().scroll_range();
    assert_eq!((range.width, range.height), (0.0, 0.0));
}

#[test]
fn a_list_that_scrolls_up_and_down_does_not_scroll_sideways() {
    let mut ui = Harness::new(Page).size(320, 160);
    let (x, y) = left_top(&mut ui, "row_1").unwrap();
    ui.drag(Selector::Point(280.0, 100.0), Selector::Point(180.0, 100.0))
        .unwrap();
    ui.flick(Selector::Point(280.0, 100.0), Selector::Point(160.0, 100.0), 50)
        .unwrap();
    ui.advance(2000);
    ui.scroll_at(220.0, 60.0, 80.0, 0.0).unwrap();
    assert_eq!(left_top(&mut ui, "row_1"), Some((x, y)), "nothing moved sideways");

    ui.drag(Selector::Point(220.0, 100.0), Selector::Point(220.0, 40.0))
        .unwrap();
    ui.advance(2000);
    assert_eq!(
        left_top(&mut ui, "row_1"),
        Some((x, y - 60.0)),
        "a drag up and down still scrolls"
    );
}

struct Nested;

impl App for Nested {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        let row = Element::container("row")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                size: px(300.0, 80.0),
                overflow_x: Overflow::ScrollHidden,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children((0..6).map(|tile| {
                Element::container(format!("tile_{tile}")).layout(LayoutStyle {
                    size: px(120.0, 80.0),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
            }));
        let filler = Element::container("filler").layout(LayoutStyle {
            size: px(300.0, 600.0),
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: px(300.0, 300.0),
                overflow_y: Overflow::ScrollHidden,
                ..LayoutStyle::default()
            })
            .drag_scrolls(None)
            .with_children([row, filler])
    }
}

#[test]
fn a_drag_that_goes_mostly_down_scrolls_the_list_and_not_the_row_inside_it() {
    let mut ui = Harness::new(Nested).size(300, 300).drag_scrolls(true);
    let row_before = ui.layout().unwrap().get(&"tile_1".into()).unwrap().rect;
    ui.drag(Selector::Point(150.0, 60.0), Selector::Point(120.0, 10.0))
        .unwrap();
    let rect = ui.layout().unwrap().get(&"tile_1".into()).unwrap().rect;
    assert!(rect.y < row_before.y, "the list scrolled");
    assert!(
        (rect.x - row_before.x).abs() < f32::EPSILON,
        "the row stayed: {} -> {}",
        row_before.x,
        rect.x
    );
}

#[test]
fn a_drag_that_goes_mostly_sideways_scrolls_the_row_and_not_the_list() {
    let mut ui = Harness::new(Nested).size(300, 300).drag_scrolls(true);
    let before = ui.layout().unwrap().get(&"tile_1".into()).unwrap().rect;
    ui.drag(Selector::Point(250.0, 40.0), Selector::Point(100.0, 25.0))
        .unwrap();
    let rect = ui.layout().unwrap().get(&"tile_1".into()).unwrap().rect;
    assert!(rect.x < before.x, "the row scrolled");
    assert!((rect.y - before.y).abs() < f32::EPSILON, "the list stayed");
}
