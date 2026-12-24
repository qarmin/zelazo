//! Sliders under the pointer and the keys: upright, logarithmic and with two thumbs.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{RangeInput, RangeState, column, range_slider, row, slider};

struct Desk {
    volume: f64,
    zoom: f64,
    price: RangeState,
    changes: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Volume(f64),
    Zoom(f64),
    Price(RangeInput),
}

impl App for Desk {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Volume(volume) => self.volume = volume,
            Msg::Zoom(zoom) => self.zoom = zoom,
            Msg::Price(input) => self.changes.extend(self.price.apply(input)),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "page",
            Space::Md,
            [
                row(
                    cx,
                    "upright",
                    Space::Md,
                    [slider("volume", "Volume", self.volume, 0.0..=100.0)
                        .vertical(116.0)
                        .on_change(Msg::Volume)],
                ),
                slider("zoom", "Zoom", self.zoom, 1.0..=10_000.0)
                    .width(216.0)
                    .logarithmic(1.0)
                    .on_change(Msg::Zoom),
                range_slider(cx, "price", "Price", &self.price, 0.0..=100.0)
                    .width(116.0)
                    .build(Msg::Price),
            ],
        )
    }
}

fn desk() -> Harness<Desk> {
    Harness::new(Desk {
        volume: 0.0,
        zoom: 1.0,
        price: RangeState::new(20.0, 60.0),
        changes: Vec::new(),
    })
    .size(300, 260)
}

/// A window point inside the node `key`, from its top left corner.
fn point(h: &mut Harness<Desk>, key: &str, x: f32, y: f32) -> (f32, f32) {
    let rect = h.rect(key).expect("a node");
    (rect.x + x, rect.y + y)
}

fn focus(h: &Harness<Desk>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str)
}

#[test]
fn an_upright_slider_grows_upwards() {
    let mut h = desk();
    let (x, y) = point(&mut h, "volume", 12.0, 28.0);
    h.click(Selector::Point(x, y)).unwrap();
    assert_eq!(h.app().volume, 80.0);
    h.press_down((x, y)).unwrap();
    h.drag_to(x, y + 25.0).unwrap();
    h.release((x, y + 25.0)).unwrap();
    assert_eq!(h.app().volume, 55.0);
    h.key(Key::Up).unwrap();
    assert_eq!(h.app().volume, 56.0);
    h.assert_clean();
}

#[test]
fn the_middle_of_a_logarithmic_track_is_the_middle_decade() {
    let mut h = desk();
    let (x, y) = point(&mut h, "zoom", 108.0, 12.0);
    h.click(Selector::Point(x, y)).unwrap();
    assert_eq!(h.app().zoom, 100.0);
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().zoom, 110.0);
    h.assert_clean();
}

#[test]
fn a_press_takes_the_nearer_thumb_with_the_focus_and_a_drag_stops_it_at_the_other() {
    let mut h = desk();
    let from = point(&mut h, "price", 8.0 + 30.0, 12.0);
    h.press_down(from).unwrap();
    assert_eq!((h.app().price.low, h.app().price.high), (30.0, 60.0));
    assert!(h.app().price.is_dragging());
    assert_eq!(focus(&h), Some("price-low"));
    assert!(!h.runtime().ui().focus_visible, "a press shows no focus ring");
    h.release(from).unwrap();
    assert!(!h.app().price.is_dragging());

    h.key(Key::Right).unwrap();
    assert_eq!(
        h.app().price.low,
        31.0,
        "the keys go on with the thumb that was pressed"
    );
    h.key(Key::Tab).unwrap();
    assert!(h.runtime().ui().focus_visible);
    h.key(Key::PageUp).unwrap();
    assert_eq!((focus(&h), h.app().price.high), (Some("price-high"), 70.0));
    assert_eq!(h.app().changes, [(30.0, 60.0), (31.0, 60.0), (31.0, 70.0)]);
    h.assert_clean();
}

#[test]
fn a_thumb_dragged_past_the_other_waits_there_and_comes_back() {
    let mut h = desk();
    let (x, y) = point(&mut h, "price", 8.0 + 20.0, 12.0);
    h.press_down((x, y)).unwrap();
    h.drag_to(x + 70.0, y).unwrap();
    assert_eq!((h.app().price.low, h.app().price.high), (60.0, 60.0));
    h.drag_to(x - 60.0, y).unwrap();
    assert_eq!(
        (h.app().price.low, h.app().price.high),
        (0.0, 60.0),
        "still the same thumb"
    );
    h.release((x - 60.0, y)).unwrap();
    h.assert_clean();
}

#[test]
fn a_value_set_outright_lands_on_a_step_inside_what_the_thumb_can_reach() {
    let mut h = desk();
    h.set_value("volume", 41.6).unwrap();
    h.set_value("zoom", 1e9).unwrap();
    assert_eq!((h.app().volume, h.app().zoom), (42.0, 10_000.0));
    h.set_value("price-low", 90.0).unwrap();
    assert_eq!(h.app().changes, [(60.0, 60.0)], "stopped by the other thumb");
    let state = h.state("price-high").unwrap();
    let limits = state.limits().unwrap();
    assert_eq!(
        (limits.min, limits.max, limits.step),
        (Some(60.0), Some(100.0), Some(1.0))
    );
    assert!(h.set_value("page", 1.0).is_err());
    assert!(h.set_value("volume", "loud").is_err());
    h.assert_clean();
}

#[test]
fn a_press_on_the_thumb_beside_its_middle_does_not_move_it() {
    let mut h = desk();
    h.set_value("volume", 50.0).unwrap();
    let (x, y) = point(&mut h, "volume", 12.0, 58.0);
    h.click(Selector::Point(x, y - 6.0)).unwrap();
    assert_eq!(h.app().volume, 50.0, "a click on the thumb");
    h.press_down((x, y - 6.0)).unwrap();
    h.drag_to(x, y - 16.0).unwrap();
    assert_eq!(h.app().volume, 60.0, "it moves as far as the pointer");
    h.drag_to(x, y - 6.0).unwrap();
    h.release((x, y - 6.0)).unwrap();
    assert_eq!(h.app().volume, 50.0);
    h.click(Selector::Point(x, y - 12.0)).unwrap();
    assert_eq!(h.app().volume, 62.0, "a click on the track beside it");
    h.assert_clean();
}

#[test]
fn a_thumb_of_two_keeps_its_distance_to_the_pointer_too() {
    let mut h = desk();
    let from = point(&mut h, "price", 8.0 + 60.0 + 5.0, 12.0);
    h.press_down(from).unwrap();
    assert!(h.app().price.is_dragging());
    assert!(h.app().changes.is_empty(), "{:?}", h.app().changes);
    h.drag_to(from.0 + 10.0, from.1).unwrap();
    h.release((from.0 + 10.0, from.1)).unwrap();
    assert_eq!(h.app().changes, [(20.0, 70.0)]);
    h.assert_clean();
}

#[test]
fn two_thumbs_in_one_place_part_the_way_the_pointer_goes() {
    for (way, expected) in [(-30.0, (30.0, 60.0)), (20.0, (60.0, 80.0))] {
        let mut h = desk();
        h.set_value("price-low", 60.0).unwrap();
        for beside in [-3.0, 3.0] {
            let from = point(&mut h, "price", 8.0 + 60.0 + beside, 12.0);
            h.press_down(from).unwrap();
            h.drag_to(from.0 + way, from.1).unwrap();
            assert_eq!((h.app().price.low, h.app().price.high), expected, "{way} from {beside}");
            h.drag_to(from.0, from.1).unwrap();
            h.release(from).unwrap();
            assert_eq!((h.app().price.low, h.app().price.high), (60.0, 60.0));
        }
        h.assert_clean();
    }
}
