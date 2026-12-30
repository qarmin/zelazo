//! A slider as wide as its place, whose value counts once it is let go: the seek bar of a player.

use zelazo_app::{App, Element, Key, Slide, Space, Task, ViewCx};
use zelazo_ir::Dimension;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{column, label, row, slider};

#[derive(Default)]
struct Player {
    at: f64,
    held: Option<f64>,
    sought: Vec<f64>,
}

#[derive(Clone, Copy, Debug)]
enum Msg {
    Seek(Slide),
    Low(f64),
}

impl App for Player {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Seek(Slide { value, settled: true }) => {
                self.held = None;
                self.at = value;
                self.sought.push(value);
            }
            Msg::Seek(Slide { value, .. }) => self.held = Some(value),
            Msg::Low(value) => self.at = value,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let shown = self.held.unwrap_or(self.at);
        let seek = slider("seek", "Position", shown, 0.0..=100.0)
            .fills(cx)
            .on_slide(Msg::Seek);
        let low = slider("low", "Lower", self.at, 0.0..=100.0)
            .fills(cx)
            .on_change(Msg::Low);
        let times = row(
            cx,
            "times",
            Space::Sm,
            [label("now", "0:00"), seek, label("all", "9:59")],
        );
        column(cx, "page", Space::Md, [times, low])
    }
}

fn thumb(h: &mut Harness<Player>, slider: &str) -> f32 {
    let thumb = h.rect(format!("{slider}-thumb")).expect("a thumb");
    thumb.center().x
}

#[test]
fn it_takes_the_room_left_in_its_row_and_the_width_of_its_column() {
    let mut h = Harness::new(Player {
        at: 100.0,
        ..Player::default()
    })
    .size(600, 200);
    for width in [600, 300, 900] {
        h.resize(width, 200);
        h.settle();
        let (seek, all) = (h.rect("seek").unwrap(), h.rect("all").unwrap());
        assert!(
            (all.x - seek.right() - 8.0).abs() < 1.0 && all.right() <= width as f32 + 0.5,
            "{seek:?} {all:?}"
        );
        assert_eq!(h.rect("low").unwrap().width, width as f32);
        assert_eq!(h.rect("low").unwrap().height, seek.height);
        assert!(
            seek.right() - thumb(&mut h, "seek") < 12.0,
            "the thumb is at the end of the new width"
        );
    }
    h.assert_clean();
}

#[test]
fn the_value_settles_when_the_button_is_up_and_at_once_by_a_key() {
    let mut h = Harness::new(Player::default()).size(600, 200);
    h.settle();
    let seek = h.rect("seek").unwrap();
    let (y, middle) = (seek.center().y, seek.center().x);
    h.press_down(Selector::Point(seek.x + 20.0, y)).unwrap();
    h.drag_to(middle, y).unwrap();
    assert_eq!((h.app().at, h.app().held.map(f64::round)), (0.0, Some(50.0)));
    h.release(Selector::Point(middle, y)).unwrap();
    assert_eq!((h.app().sought.as_slice(), h.app().held), ([50.0].as_slice(), None));
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().sought, [50.0, 51.0]);
    h.press_down(Selector::Point(middle, y)).unwrap();
    h.drag_to(middle + 100.0, y).unwrap();
    h.key(Key::Escape).unwrap();
    h.release(Selector::Point(middle + 100.0, y)).unwrap();
    assert_eq!((h.app().at, h.app().held), (51.0, None));
}

#[test]
fn a_window_too_narrow_for_it_leaves_no_fault() {
    let mut h = Harness::new(Player::default()).size(70, 200);
    h.settle();
    assert!(h.rect("seek").unwrap().width >= 0.0);
}

struct Thirds;

impl App for Thirds {
    type Msg = f64;

    fn update(&mut self, _: f64) -> Task<f64> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<f64> {
        let part = |key: &str, element: Element<f64>| {
            Element::container(key).child(element).map_node(|mut node| {
                node.layout.grow = 1.0;
                node.layout.basis = Dimension::Px(0.0);
                node.layout.min_size.width = Dimension::Px(0.0);
                node
            })
        };
        let middle = slider("seek", "Position", 0.5, 0.0..=1.0).fills(cx).on_change(|at| at);
        let parts = [
            part("before", label("now", "0:00")),
            part("middle", middle),
            part("after", label("all", "9:59")),
        ];
        row(cx, "parts", Space::Sm, parts)
    }
}

#[test]
fn a_part_of_a_unit_left_over_is_no_content_out_of_the_box() {
    let mut h = Harness::new(Thirds).size(600, 200);
    for width in 380..400 {
        h.resize(width, 200);
        h.settle();
        h.assert_clean();
    }
}
