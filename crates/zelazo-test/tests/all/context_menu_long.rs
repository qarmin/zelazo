//! A context menu taller than the window is cut to the window and its items scroll.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::context_menu;

const ITEMS: usize = 40;

struct Long;

impl App for Long {
    type Msg = usize;

    fn update(&mut self, _: usize) -> Task<usize> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let items = (0..ITEMS).map(|i| format!("Item {i}"));
        Element::container("root").child(context_menu(cx, "menu", (40.0, 30.0), items, |i| i, usize::MAX))
    }
}

#[test]
fn a_menu_taller_than_the_window_fits_it_and_scrolls_to_its_last_item() {
    let mut h = Harness::new(Long).size(320, 240);
    let menu = h.rect("menu").unwrap();
    assert!(menu.y >= 0.0 && menu.y + menu.height <= 240.0, "{menu:?}");
    assert!(menu.height > 200.0, "it uses the window's height: {menu:?}");
    let last = format!("menu-item-{}", ITEMS - 1);
    assert!(
        h.rect(last.as_str()).unwrap().y > 240.0,
        "the last item starts below the window"
    );
    h.scroll("menu", 0.0, 2000.0).unwrap();
    let item = h.rect(last.as_str()).unwrap();
    assert!(
        item.y >= 0.0 && item.y + item.height <= 240.0,
        "scrolled into the window: {item:?}"
    );
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.assert_clean();
}

#[test]
fn up_and_down_scroll_the_focused_item_into_view() {
    let mut h = Harness::new(Long).size(320, 240);
    h.focus("menu-item-0").unwrap();
    for _ in 1..ITEMS {
        h.press_key(Key::Down, Modifiers::NONE).unwrap();
    }
    let last = format!("menu-item-{}", ITEMS - 1);
    let item = h.rect(last.as_str()).unwrap();
    assert!(
        item.y >= 0.0 && item.y + item.height <= 240.0,
        "the focused item is in the window: {item:?}"
    );
    for _ in 1..ITEMS {
        h.press_key(Key::Up, Modifiers::NONE).unwrap();
    }
    let first = h.rect("menu-item-0").unwrap();
    assert!(first.y >= 0.0, "back up to the first item: {first:?}");
}
