//! What a press leaves behind when it ends as a double click or is taken away.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{NodeKey, Role};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, virtual_list};

#[derive(Default)]
struct Page(Vec<&'static str>);

impl App for Page {
    type Msg = &'static str;

    fn update(&mut self, msg: &'static str) -> Task<&'static str> {
        self.0.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<&'static str> {
        let tile = Element::new("tile", Role::Button)
            .named("Tile")
            .width(100.0)
            .height(40.0)
            .on_double_press("double")
            .on_hold(|_| Some("hold"));
        let list = virtual_list(cx, "list", "List", 1000, 20.0)
            .height(200.0)
            .build(|row| Element::text(format!("line-{row}"), row.to_string()))
            .drag_scrolls(None);
        let other = button(cx, "other", "Other").on_press("other");
        column(cx, "root", Space::Md, [tile, list, other])
    }
}

fn page() -> Harness<Page> {
    let mut h = Harness::new(Page::default()).size(200, 320);
    h.frame().expect("a frame");
    h
}

fn thumb(h: &mut Harness<Page>) -> (f32, f32) {
    let list = h.rect("list").expect("the list");
    (list.right() - 4.0, list.y + 6.0)
}

fn offset(h: &Harness<Page>) -> f64 {
    let scroll = &h.runtime().ui().scroll;
    scroll.get(&NodeKey::new("list")).map_or(0.0, |offset| offset.y)
}

#[test]
fn nothing_is_held_after_a_double_click() {
    let mut h = page();
    h.click_times("tile", 2).unwrap();
    h.advance(2000);
    assert_eq!(h.app().0, ["double"]);
}

#[test]
fn a_scroll_bar_is_let_go_when_the_press_is_taken_away() {
    let mut h = page();
    let thumb = thumb(&mut h);
    h.press_down(thumb).unwrap();
    h.cancel_press();
    h.click("other").unwrap();
    assert_eq!(h.app().0, ["other"]);
}

#[test]
fn a_scroll_bar_taken_in_a_glide_stops_it() {
    let mut h = page();
    h.flick((50.0, 220.0), (50.0, 80.0), 60).unwrap();
    h.advance(50);
    let gliding = offset(&h);
    h.advance(50);
    assert!(offset(&h) > gliding, "it glides");
    let thumb = thumb(&mut h);
    h.press_down(thumb).unwrap();
    let held = offset(&h);
    h.advance(500);
    assert_eq!(offset(&h), held);
}
