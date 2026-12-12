//! `Element::drag_scrolls_elastic`: a drag past an end of the list pulls its content on at half the finger's speed,
//! the scroll offset staying at the end, and the release springs it back on the application's clock.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size, Style};
use zelazo_layout::Rect;
use zelazo_scene::Op;
use zelazo_test::{Harness, Selector};

const ROW: f32 = 20.0;

struct List {
    elastic: bool,
}

impl App for List {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let size = |width, height| Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        };
        let row = |index: usize| {
            Element::container(format!("row_{index}"))
                .layout(LayoutStyle {
                    size: size(200.0, ROW),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(if index.is_multiple_of(2) { "#ff0000" } else { "#0000ff" }.into()),
                    ..Style::default()
                })
                .on_press(())
        };
        let list = Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: size(200.0, 100.0),
                overflow_y: Overflow::ScrollHidden,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children((0..10).map(row));
        let list = if self.elastic {
            list.drag_scrolls_elastic(None)
        } else {
            list.drag_scrolls(None)
        };
        Element::container("root").child(list)
    }
}

fn list(elastic: bool) -> Harness<List> {
    Harness::new(List { elastic }).size(240, 160)
}

fn offset(h: &Harness<List>) -> f64 {
    h.runtime()
        .ui()
        .scroll
        .get(&"list".into())
        .map_or(0.0, |scroll| scroll.y)
}

/// Where the fill of a row is drawn, and its clip.
fn drawn(h: &mut Harness<List>, key: &str) -> (Rect, Option<Rect>) {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { rect, .. } if command.key.as_str() == key => Some((rect, command.clip)),
            _ => None,
        })
        .expect("the row's fill")
}

#[test]
fn a_drag_past_the_start_pulls_the_content_by_half_and_the_release_springs_it_back() {
    let mut h = list(true);
    h.press_down(Selector::Point(100.0, 20.0)).unwrap();
    h.drag_to(100.0, 80.0).unwrap();
    assert_eq!(offset(&h), 0.0, "the offset stays at the start");
    let (row, clip) = drawn(&mut h, "row_0");
    assert_eq!(row.y, 30.0, "pulled down by half of the 60 the finger went");
    assert_eq!(
        clip.map(|clip| (clip.y, clip.height)),
        Some((0.0, 100.0)),
        "the list's clip stays"
    );
    h.drag_to(100.0, 50.0).unwrap();
    assert_eq!(drawn(&mut h, "row_0").0.y, 15.0, "going back takes up the pull first");
    h.release(Selector::Point(100.0, 50.0)).unwrap();
    assert!(!h.gliding(), "it springs back instead of gliding");
    assert!(h.next_animation_ms().is_some(), "the spring wants frames");
    h.advance(48);
    let springing = drawn(&mut h, "row_0").0.y;
    assert!(springing > 0.0 && springing < 15.0, "on its way back: {springing}");
    h.advance(1000);
    assert_eq!(drawn(&mut h, "row_0").0.y, 0.0, "back at the start");
    assert_eq!(h.next_animation_ms(), None, "at rest: no more frames");
    h.assert_clean();
}

#[test]
fn a_drag_past_the_end_scrolls_to_the_end_and_pulls_on_from_there() {
    let mut h = list(true);
    h.press_down(Selector::Point(100.0, 90.0)).unwrap();
    h.drag_to(100.0, 10.0).unwrap();
    h.drag_to(100.0, -110.0).unwrap();
    assert_eq!(offset(&h), 100.0, "scrolled to the end of 200 in 100");
    // The finger went 200: 100 scrolled the list to its end, the other 100 pull it on by 50.
    assert_eq!(drawn(&mut h, "row_9").0.y, 80.0 - 50.0);
    h.release(Selector::Point(100.0, -110.0)).unwrap();
    h.advance(1000);
    assert_eq!(drawn(&mut h, "row_9").0.y, 80.0);
    assert_eq!(offset(&h), 100.0);
    h.assert_clean();
}

#[test]
fn a_list_that_is_not_elastic_stops_at_its_end() {
    let mut h = list(false);
    h.press_down(Selector::Point(100.0, 20.0)).unwrap();
    h.drag_to(100.0, 80.0).unwrap();
    assert_eq!(drawn(&mut h, "row_0").0.y, 0.0);
    h.release(Selector::Point(100.0, 80.0)).unwrap();
    assert_eq!(h.next_animation_ms(), None);
    h.assert_clean();
}

#[test]
fn the_pointer_finds_a_row_where_the_pull_draws_it() {
    let mut h = list(true);
    h.press_down(Selector::Point(100.0, 20.0)).unwrap();
    h.drag_to(100.0, 80.0).unwrap();
    h.release(Selector::Point(100.0, 80.0)).unwrap();
    h.frame().unwrap();
    assert_eq!(
        h.resolve(Selector::Point(100.0, 35.0)).unwrap().as_str(),
        "row_0",
        "row 0 is drawn 30 lower while it springs back"
    );
    h.advance(1000);
    assert_eq!(h.resolve(Selector::Point(100.0, 35.0)).unwrap().as_str(), "row_1");
}

#[test]
fn a_flick_that_runs_into_the_end_at_speed_bounces_past_it_and_back() {
    let mut h = list(true);
    h.flick(Selector::Point(100.0, 90.0), Selector::Point(100.0, 10.0), 48)
        .unwrap();
    let mut furthest = f32::MAX;
    for _ in 0..40 {
        h.advance(16);
        furthest = furthest.min(drawn(&mut h, "row_5").0.y);
    }
    assert_eq!(offset(&h), 100.0, "the offset stops at the end");
    assert!(furthest < -15.0, "the content went on past the end: {furthest}");
    h.advance(1000);
    assert_eq!(drawn(&mut h, "row_5").0.y, 0.0, "and came back");
    assert_eq!(h.next_animation_ms(), None);
    h.assert_clean();

    let mut slow = list(true);
    slow.flick(Selector::Point(100.0, 60.0), Selector::Point(100.0, 50.0), 64)
        .unwrap();
    slow.advance(2000);
    assert!(offset(&slow) < 100.0, "a slow flick stops short of the end");
    let rest = 100.0 - offset(&slow) as f32;
    assert_eq!(drawn(&mut slow, "row_5").0.y, rest, "and nothing is pulled");
}
