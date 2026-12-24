//! A press, a drag or a release whose handler wants nothing of it is no error, and the press still ends.

use std::sync::Arc;

use zelazo_app::{App, Element, Handler, Space, Task, ViewCx};
use zelazo_ir::{Dimension, EventKind, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

#[derive(Default)]
struct Page(u32);

const PICKY: &str = "picky";
const KINDS: [EventKind; 6] = [
    EventKind::PointerDown,
    EventKind::Drag,
    EventKind::Drop,
    EventKind::PointerUp,
    EventKind::ContextMenu,
    EventKind::DoublePress,
];

fn tall(height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(200.0),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.0 += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let picky = KINDS.into_iter().fold(Element::container(PICKY), |element, kind| {
            element.on_event(Handler::Map(Arc::new(|_| None)), kind)
        });
        let rows = (0..20).map(|row| Element::container(format!("row-{row}")).layout(tall(40.0)));
        let list = [button(cx, "add", "Add").on_press(()), picky.layout(tall(60.0))];
        column(cx, "page", Space::Sm, list.into_iter().chain(rows)).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(300.0),
                height: Dimension::Px(200.0),
            },
            direction: FlexDirection::Column,
            overflow_y: Overflow::Scroll,
            ..LayoutStyle::default()
        })
    }
}

#[test]
fn a_press_nobody_wants_sends_nothing_and_fails_nothing() {
    let mut h = Harness::new(Page::default()).size(300, 200);
    assert_eq!(h.click(PICKY).unwrap(), None);
    assert_eq!(h.double_click(PICKY).unwrap(), None);
    assert_eq!(h.context_click(PICKY).unwrap(), None);
    h.drag(PICKY, "add").unwrap();
    assert_eq!(h.app().0, 0);
    h.click("add").unwrap();
    assert_eq!(h.app().0, 1);
}

#[test]
fn a_finger_that_taps_what_wants_no_press_leaves_nothing_pressed() {
    let mut h = Harness::new(Page::default()).size(300, 200).drag_scrolls(true);
    let clicked = h.click(PICKY);
    let tree = h.tree().unwrap();
    let pressed: Vec<_> = tree.nodes.iter().filter(|node| node.pressed).collect();
    assert!(pressed.is_empty(), "{pressed:?}");
    assert_eq!(clicked.unwrap(), None);
}
