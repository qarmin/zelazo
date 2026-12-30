//! A box scrolls only along the axes whose overflow is `Scroll` or `ScrollHidden`: content wider than a box that
//! clips it, or wider than a list that scrolls up and down, stays where layout put it under a drag, a flick and the
//! wheel, also when every drag scrolls (a touch screen).
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size, WritingDirection};
use zelazo_layout::Rect;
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

/// A row that scrolls sideways, in a page that scrolls up and down or in one that does not.
struct Nested {
    page_scrolls: bool,
    from_right: bool,
}

const NESTED: Nested = Nested {
    page_scrolls: true,
    from_right: false,
};

impl App for Nested {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let direction = if self.from_right {
            WritingDirection::Rtl
        } else {
            WritingDirection::Ltr
        };
        cx.directed(direction, |cx| self.page(cx))
    }
}

impl Nested {
    fn page(&self, cx: &ViewCx) -> Element<()> {
        // Of a size of its own, in a box laid from the left: a row that scrolls itself is in `scroll_reversed.rs`.
        let strip = Element::container("strip")
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                size: px(720.0, 80.0),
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
        let row = Element::container("row")
            .layout(LayoutStyle {
                size: px(300.0, 80.0),
                overflow_x: Overflow::ScrollHidden,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(strip);
        let filler = Element::container("filler").layout(LayoutStyle {
            size: px(300.0, if self.page_scrolls { 600.0 } else { 100.0 }),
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
    let mut ui = Harness::new(NESTED).size(300, 300).drag_scrolls(true);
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
    let mut ui = Harness::new(NESTED).size(300, 300).drag_scrolls(true);
    let before = ui.layout().unwrap().get(&"tile_1".into()).unwrap().rect;
    ui.drag(Selector::Point(250.0, 40.0), Selector::Point(100.0, 25.0))
        .unwrap();
    let rect = ui.layout().unwrap().get(&"tile_1".into()).unwrap().rect;
    assert!(rect.x < before.x, "the row scrolled");
    assert!((rect.y - before.y).abs() < f32::EPSILON, "the list stayed");
}

#[test]
fn a_wheel_that_turns_one_way_walks_a_row_that_scrolls_sideways_where_nothing_scrolls_up_and_down() {
    for from_right in [false, true] {
        let mut ui = Harness::new(Nested {
            page_scrolls: false,
            from_right,
        })
        .size(300, 300);
        if from_right {
            ui.scroll("row", 1000.0, 0.0).unwrap();
        }
        let x = |ui: &mut Harness<Nested>| ui.rect("tile_1").unwrap().x;
        let before = x(&mut ui);
        assert_eq!(ui.scroll_at(150.0, 40.0, 0.0, 60.0).unwrap(), Some("row".into()));
        let moved = x(&mut ui) - before;
        assert_eq!(moved, if from_right { 60.0 } else { -60.0 }, "on along the text");
        ui.scroll_at(150.0, 40.0, 0.0, -60.0).unwrap();
        assert_eq!(x(&mut ui), before);
        assert_eq!(
            ui.scroll_at(150.0, 40.0, 0.0, -60.0).unwrap(),
            None,
            "it is at its start"
        );
    }
}

#[test]
fn a_wheel_over_a_row_that_scrolls_sideways_scrolls_the_page_around_it_also_at_its_end() {
    let mut ui = Harness::new(NESTED).size(300, 300);
    let list = Some("list".into());
    assert_eq!(ui.scroll_at(150.0, 40.0, 0.0, 40.0).unwrap(), list);
    ui.scroll_at(150.0, 280.0, 0.0, -40.0).unwrap();
    assert_eq!(
        ui.scroll_at(150.0, 40.0, 0.0, -40.0).unwrap(),
        None,
        "the row does not take what the page left"
    );
    assert_eq!(ui.scroll_at(150.0, 40.0, 30.0, 0.0).unwrap(), Some("row".into()));
}

#[test]
fn the_tree_tells_a_clip_of_one_axis_by_the_window_along_the_other() {
    let mut ui = Harness::new(Page).size(320, 160);
    let tree = ui.tree().unwrap();
    let clip = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "row_1")
        .and_then(|row| row.clip);
    assert_eq!(clip, Some(Rect::new(0.0, 0.0, 320.0, 120.0)));
}
