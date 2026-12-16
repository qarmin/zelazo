//! A node under a dialog cannot be pressed by its key: the harness and the protocol refuse what a user could not do.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, Layer, LayoutStyle, Position, Role, Size, Style};
use zelazo_test::{Harness, HarnessError, Selector};

#[derive(Default)]
struct Page {
    saved: u32,
    asking: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save,
    Ask,
    Close,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Save => self.saved += 1,
            Msg::Ask => self.asking = true,
            Msg::Close => self.asking = false,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let button = |key: &'static str, msg: Msg| {
            Element::new(key, Role::Button)
                .named(key)
                .on_press(msg)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(80.0),
                        height: Dimension::Px(30.0),
                    },
                    ..LayoutStyle::default()
                })
        };
        let whole = LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(0.0),
                left: Some(0.0),
                right: Some(0.0),
                bottom: Some(0.0),
            },
            ..LayoutStyle::default()
        };
        let dialog = self.asking.then(|| {
            Element::container("shade")
                .layer(Layer::Modal)
                .layout(whole)
                .style(Style {
                    fill: Some("#00000080".into()),
                    ..Style::default()
                })
                .child(button("close", Msg::Close))
        });
        Element::container("root")
            .layout(LayoutStyle {
                gap: 100.0,
                ..LayoutStyle::default()
            })
            .child(button("save", Msg::Save))
            .child(button("ask", Msg::Ask))
            .with_children(dialog)
    }
}

#[test]
fn a_press_by_key_is_refused_while_a_dialog_lies_over_the_node() {
    let mut h = Harness::new(Page::default()).size(300, 200);
    h.click("save").unwrap();
    h.click("ask").unwrap();
    let refused = h.click("save").unwrap_err();
    assert!(
        matches!(&refused, HarnessError::Covered { node, by } if node.as_str() == "save" && by.as_str() == "close"),
        "{refused}"
    );
    assert_eq!(refused.to_string(), "node save cannot be pressed: close lies over it");
    assert!(matches!(h.double_click("save"), Err(HarnessError::Covered { .. })));
    let under_the_shade = h.press_down("ask").unwrap_err();
    assert_eq!(
        under_the_shade.to_string(),
        "node ask cannot be pressed: shade lies over it"
    );
    assert_eq!(h.app().saved, 1);
    // A press at the point lands on what is on top there, as the mouse does: the dialog's own button.
    let save = h.rect("save").unwrap();
    h.click(Selector::Point(save.x + 5.0, save.y + 5.0)).unwrap();
    assert_eq!((h.app().saved, h.app().asking), (1, false));
    h.click("ask").unwrap();
    // What is in the dialog is pressed as ever, and so is the page once the dialog is gone.
    h.click("close").unwrap();
    h.click("save").unwrap();
    assert_eq!(h.app().saved, 2);
    h.assert_clean();
}

#[test]
fn the_pointer_does_not_reach_through_the_backdrop_of_a_dialog() {
    let mut h = Harness::new(Page::default()).size(300, 200);
    let ask = h.rect("ask").unwrap();
    let (x, y) = (ask.x + 5.0, ask.y + 5.0);
    h.hover((x, y)).unwrap();
    assert_eq!(
        h.runtime().ui().hover.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("ask")
    );
    h.click((x, y)).unwrap();
    assert!(h.app().asking);
    h.hover((x, y)).unwrap();
    assert_eq!(
        h.runtime().ui().hover,
        None,
        "the backdrop hides the button from the pointer"
    );
    h.press_at((x, y), zelazo_app::Modifiers::NONE, 1).unwrap();
    assert_eq!(h.runtime().ui().pressed, None);
    assert_eq!(h.release_at((x, y), 1).unwrap(), None);
    assert_eq!(h.click((x, y)).unwrap(), None);
    assert_eq!((h.app().saved, h.app().asking), (0, true));
    h.assert_clean();
}

struct Stacked;

impl App for Stacked {
    type Msg = &'static str;

    fn update(&mut self, _: &'static str) -> Task<&'static str> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<&'static str> {
        let placed = |key: &'static str, left: f32, decorative: bool| {
            let element = Element::new(key, if decorative { Role::Group } else { Role::Button })
                .named(key)
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        top: Some(10.0),
                        left: Some(left),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(80.0),
                        height: Dimension::Px(30.0),
                    },
                    ..LayoutStyle::default()
                });
            if decorative { element } else { element.on_press(key) }
        };
        Element::container("root").with_children([
            placed("under", 10.0, false),
            placed("over", 30.0, false),
            placed("free", 150.0, false),
            placed("badge", 160.0, true),
        ])
    }
}

#[test]
fn a_sibling_drawn_over_the_node_in_the_same_layer_refuses_the_press_but_a_decoration_does_not() {
    let mut h = Harness::new(Stacked).size(300, 100);
    let refused = h.click("under").unwrap_err();
    assert!(
        matches!(&refused, HarnessError::Covered { node, by } if node.as_str() == "under" && by.as_str() == "over"),
        "{refused}"
    );
    assert_eq!(h.click("over").unwrap(), Some("over"));
    // A press at that point reaches the button through a node that hears nothing, so does a press by key.
    assert_eq!(h.click("free").unwrap(), Some("free"));
}
