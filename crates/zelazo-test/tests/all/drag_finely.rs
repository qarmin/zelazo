//! Shift slows a drag of a slider down, and Escape brings back the value the drag began with.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_theme::Color;
use zelazo_widgets::{
    ColorInput, ColorPickerState, RangeInput, RangeState, Split, color_picker, column, label, range_slider, row,
    slider, split_view,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Volume(f64),
    Price(RangeInput),
    Side(f32),
    Color(ColorInput),
    Escaped,
}

struct Page {
    volume: f64,
    price: RangeState,
    side: f32,
    color: ColorPickerState,
    escaped: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Volume(volume) => self.volume = volume,
            Msg::Price(input) => drop(self.price.apply(input)),
            Msg::Side(side) => self.side = side,
            Msg::Color(input) => drop(self.color.apply(input)),
            Msg::Escaped => self.escaped = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let panes = split_view(
            cx,
            "panes",
            Split::Horizontal,
            self.side,
            label("a", "a"),
            label("b", "b"),
        );
        column(
            cx,
            "page",
            Space::Md,
            [
                // A step of 0.1 and 100 units of way for 100 values.
                slider("volume", "Volume", self.volume, 0.0..=100.0)
                    .step(0.1)
                    .width(116.0)
                    .on_change(Msg::Volume),
                range_slider(cx, "price", "Price", &self.price, 0.0..=100.0)
                    .step(0.1)
                    .width(116.0)
                    .build(Msg::Price),
                row(cx, "split", Space::Xs, [panes.on_resize(Msg::Side)]).height(40.0),
                color_picker(cx, "color", "Color", &self.color, Msg::Color),
            ],
        )
        .on_shortcut(|key, _| (key == Key::Escape).then_some(Msg::Escaped))
    }
}

fn page() -> Harness<Page> {
    Harness::new(Page {
        volume: 50.0,
        price: RangeState::new(20.0, 60.0),
        side: 100.0,
        color: ColorPickerState::new(Color::rgb(0x33, 0x66, 0xcc)),
        escaped: false,
    })
    .size(400, 600)
}

/// Puts the button down in the middle of `key` and returns where.
fn hold(h: &mut Harness<Page>, key: &str) -> (f32, f32) {
    let rect = h.rect(key).expect("a node");
    let at = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    h.press_down(at).expect("a press");
    at
}

#[test]
fn shift_slows_the_drag_of_a_slider_until_the_release_and_nothing_jumps() {
    let mut h = page();
    let (x, y) = hold(&mut h, "volume-thumb");
    h.drag_to(x + 10.0, y).unwrap();
    assert_eq!(h.app().volume, 60.0);
    h.set_modifiers(Modifiers::SHIFT);
    h.drag_to(x + 20.0, y).unwrap();
    assert_eq!(h.app().volume, 61.0, "a tenth of the way");
    h.drag_to(x + 23.0, y).unwrap();
    assert_eq!(h.app().volume, 61.3);
    h.set_modifiers(Modifiers::NONE);
    h.drag_to(x + 24.0, y).unwrap();
    assert_eq!(h.app().volume, 62.3, "on from there");
    h.release((x + 24.0, y)).unwrap();

    let (x, y) = hold(&mut h, "volume-thumb");
    h.drag_to(x - 2.3, y).unwrap();
    assert_eq!(
        h.app().volume,
        60.0,
        "the next drag goes on from the value, not from the pixel"
    );
    h.assert_clean();
}

#[test]
fn shift_slows_the_drag_of_a_thumb_of_two() {
    let mut h = page();
    let (x, y) = hold(&mut h, "price-low");
    h.set_modifiers(Modifiers::SHIFT);
    h.drag_to(x + 20.0, y).unwrap();
    assert_eq!((h.app().price.low, h.app().price.high), (22.0, 60.0));
    h.assert_clean();
}

#[test]
fn escape_brings_back_what_a_slider_a_range_a_divider_and_a_hue_were() {
    let mut h = page();
    let hue = |h: &Harness<Page>| h.app().color.color.to_hex();
    let color = hue(&h);
    for key in ["volume-thumb", "price-high", "panes-divider", "color-hue"] {
        let (x, y) = hold(&mut h, key);
        h.drag_to(x + 13.0, y).unwrap();
        assert!(matches!(h.key(Key::Escape).unwrap(), KeyOutcome::Message(_)), "{key}");
        h.drag_to(x + 20.0, y).unwrap();
        h.release((x + 20.0, y)).unwrap();
    }
    let page = h.app();
    assert_eq!((page.volume, page.side), (50.0, 100.0));
    assert_eq!((page.price.low, page.price.high), (20.0, 60.0));
    assert!(!page.price.is_dragging() && !page.escaped);
    assert_eq!(hue(&h), color);
    h.key(Key::Escape).unwrap();
    assert!(h.app().escaped, "nothing is dragged, so the key is the application's");
    h.assert_clean();
}

#[test]
fn a_finger_that_is_taken_away_gives_the_value_back_and_a_release_keeps_it() {
    let mut h = page();
    let (x, y) = hold(&mut h, "volume-thumb");
    h.drag_to(x + 30.0, y).unwrap();
    h.cancel_press();
    assert_eq!(h.app().volume, 50.0);
    let (x, y) = hold(&mut h, "volume-thumb");
    h.drag_to(x + 30.0, y).unwrap();
    h.release((x + 30.0, y)).unwrap();
    h.cancel_press();
    assert_eq!(h.app().volume, 80.0);
    h.assert_clean();
}
