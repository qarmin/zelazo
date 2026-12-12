//! A view that draws something only while a press is down on a node (`ViewCx::is_pressed`), as an on-screen keyboard
//! shows a held key larger over itself.

use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Size};
use zelazo_test::Harness;

struct Key {
    asks: bool,
    builds: AtomicUsize,
}

fn at<Msg>(element: Element<Msg>, top: f32) -> Element<Msg> {
    element.layout(LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(20.0),
            top: Some(top),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(60.0),
            height: Dimension::Px(40.0),
        },
        ..LayoutStyle::default()
    })
}

impl App for Key {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let key = at(Element::container("key"), 60.0).named("A").on_press(());
        let held = self.asks && cx.is_pressed("key");
        Element::container("keyboard")
            .child(key)
            .with_children(held.then(|| at(Element::text("bubble", "A"), 10.0)))
    }
}

#[test]
fn what_a_held_node_shows_comes_with_the_press_and_goes_with_the_release() {
    let mut h = Harness::new(Key {
        asks: true,
        builds: AtomicUsize::new(0),
    })
    .size(200, 200);
    assert!(h.rect("bubble").is_err(), "nothing is pressed yet");
    h.hover("key").unwrap();
    assert!(h.rect("bubble").is_err(), "hovered is not pressed");
    h.press_down("key").unwrap();
    assert_eq!(h.text("bubble").as_deref(), Some("A"));
    assert_eq!(h.release("key").unwrap(), Some(()), "the press is still a click");
    assert!(h.rect("bubble").is_err(), "gone with the release");
}

#[test]
fn a_view_that_never_asks_is_not_built_again_by_a_press() {
    let mut h = Harness::new(Key {
        asks: false,
        builds: AtomicUsize::new(0),
    })
    .size(200, 200);
    h.hover("key").unwrap();
    let before = h.app().builds.load(Ordering::Relaxed);
    h.press_down("key").unwrap();
    assert_eq!(h.app().builds.load(Ordering::Relaxed), before);
}
