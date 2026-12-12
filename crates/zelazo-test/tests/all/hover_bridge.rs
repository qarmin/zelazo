//! A submenu floating beside its item with a gap: with `Anchor::bridge` the pointer crossing the gap stays on the
//! item, so a hover that opened the submenu does not close it on the way in.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Anchor, AnchorSide, Dimension, FlexDirection, LayoutStyle, Size};
use zelazo_test::{Harness, Selector};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Hovered(bool),
}

struct Menu {
    bridge: bool,
    hovers: Vec<bool>,
}

impl App for Menu {
    type Msg = Msg;

    fn update(&mut self, Msg::Hovered(over): Msg) -> Task<Msg> {
        self.hovers.push(over);
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let sized = |width: f32| LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(40.0),
            },
            ..LayoutStyle::default()
        };
        let anchor = Anchor::new(AnchorSide::Right).gap(8.0);
        let submenu = Element::container("submenu")
            .layout(sized(150.0))
            .anchored(if self.bridge { anchor.bridge() } else { anchor })
            .child(Element::container("sub_item").layout(sized(150.0)));
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(Element::container("open").layout(sized(200.0)))
            .child(
                Element::container("more")
                    .layout(sized(200.0))
                    .on_hover(Msg::Hovered)
                    .child(submenu),
            )
    }
}

fn crossing(bridge: bool) -> Vec<bool> {
    let mut ui = Harness::new(Menu {
        bridge,
        hovers: Vec::new(),
    });
    let more = ui.rect("more").expect("the item");
    let submenu = ui.rect("submenu").expect("the submenu");
    assert_eq!(
        submenu.x,
        more.x + more.width + 8.0,
        "the submenu lies 8 px right of its item"
    );
    let middle = more.y + more.height / 2.0;
    ui.hover("more").expect("a pointer move");
    ui.hover(Selector::Point(more.x + more.width + 4.0, middle))
        .expect("a pointer move");
    ui.hover("sub_item").expect("a pointer move");
    ui.hover(Selector::Point(
        more.x + more.width + 4.0,
        submenu.y + submenu.height + 20.0,
    ))
    .expect("a pointer move");
    assert!(ui.failures().expect("failures").is_empty());
    ui.app().hovers.clone()
}

#[test]
fn a_bridged_gap_keeps_the_hover_on_the_way_into_the_submenu() {
    assert_eq!(
        crossing(true),
        [true, false],
        "in the gap and in the submenu the item stays hovered; below the strip it is left"
    );
}

#[test]
fn without_a_bridge_the_gap_leaves_the_item() {
    assert_eq!(crossing(false), [true, false, true, false]);
}
