//! The middle button and the hover over a scroll bar through the harness.

use zelazo_app::{App, Element, PointerButton, PointerPress, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Role, Size};
use zelazo_layout::ScrollBarLook;
use zelazo_test::{Harness, Selector};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Middle(PointerPress),
    Context(PointerPress),
    Row,
}

#[derive(Default)]
struct Board {
    middles: Vec<PointerPress>,
    contexts: Vec<PointerPress>,
}

impl App for Board {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Middle(press) => self.middles.push(press),
            Msg::Context(press) => self.contexts.push(press),
            Msg::Row => {}
        }
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let rows = (0..100).map(|index| {
            Element::new(format!("row-{index}"), Role::ListItem)
                .named(format!("Row {index}"))
                .on_press(Msg::Row)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Px(20.0),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
        });
        Element::new("list", Role::List)
            .named("List")
            .on_middle_press(Msg::Middle)
            .on_context_menu(Msg::Context)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(200.0),
                },
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .with_children(rows)
    }
}

#[test]
fn a_middle_click_reaches_the_nearest_listener_with_its_button_and_position() {
    let mut h = Harness::new(Board::default()).size(300, 300);
    let list = h.rect("list").unwrap();
    h.middle_click(Selector::Point(list.x + 30.0, list.y + 45.0)).unwrap();
    h.context_click(Selector::Point(list.x + 31.0, list.y + 46.0)).unwrap();
    let (middle, context) = (h.app().middles.clone(), h.app().contexts.clone());
    assert_eq!(middle.len(), 1);
    assert_eq!(middle[0].button, PointerButton::Middle);
    assert_eq!((middle[0].x, middle[0].y), (30.0, 45.0));
    assert_eq!(context.len(), 1);
    assert_eq!(context[0].button, PointerButton::Secondary);
}

#[test]
fn a_middle_click_where_nothing_listens_is_ignored() {
    let mut h = Harness::new(Board::default()).size(300, 300);
    let list = h.rect("list").unwrap();
    let outside = h.middle_click(Selector::Point(list.x + 250.0, list.y + 5.0)).unwrap();
    assert!(outside.is_none());
    assert!(h.app().middles.is_empty());
}

#[test]
fn the_pointer_on_a_scroll_bar_hovers_nothing_behind_it() {
    let mut h = Harness::new(Board::default()).size(300, 300);
    let bar = h
        .layout()
        .unwrap()
        .get(&"list".into())
        .unwrap()
        .scroll_bars(ScrollBarLook::default())
        .into_iter()
        .next()
        .unwrap();
    let on_bar = bar.hit_area();
    let (bx, by) = (on_bar.x + on_bar.width / 2.0, on_bar.y + 10.0);
    h.hover(Selector::Point(bx, by)).unwrap();
    assert_eq!(h.runtime().ui().hover, None, "the row behind the bar is not lit");
    assert_eq!(h.hovered_at(bx, by).unwrap(), None);

    let list = h.rect("list").unwrap();
    h.hover(Selector::Point(list.x + 20.0, list.y + 30.0)).unwrap();
    assert_eq!(h.runtime().ui().hover, Some("row-1".into()));
}
