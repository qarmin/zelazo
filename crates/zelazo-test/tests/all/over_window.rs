//! `Element::over_window`: a node deep in a scrolled, clipped tree that lies over the whole window, laying out what
//! it holds in the window's box.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Dimension, Edges, Justify, Layer, LayoutStyle, Overflow, Position, Size};
use zelazo_test::Harness;

struct Page {
    open: bool,
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

impl App for Page {
    type Msg = bool;

    fn update(&mut self, open: bool) -> Task<bool> {
        self.open = open;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let host = Element::container("scrim")
            .layout(LayoutStyle {
                align_items: Align::Center,
                justify: Justify::Center,
                ..LayoutStyle::default()
            })
            .layer(Layer::Modal)
            .over_window()
            .child(Element::container("dialog").layout(sized(100.0, 60.0)));
        let mut card = Element::container("card").layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                left: Some(40.0),
                top: Some(300.0),
                right: None,
                bottom: None,
            },
            ..sized(50.0, 50.0)
        });
        if self.open {
            card = card.child(host);
        }
        Element::container("root").child(
            Element::container("list")
                .layout(LayoutStyle {
                    overflow_y: Overflow::Scroll,
                    padding: Edges::all(10.0),
                    ..sized(200.0, 150.0)
                })
                .child(Element::container("content").layout(sized(180.0, 600.0)).child(card)),
        )
    }
}

#[test]
fn a_node_over_the_window_covers_it_whatever_its_parent() {
    let mut ui = Harness::new(Page { open: true }).size(320, 240);
    ui.scroll("list", 0.0, 120.0).unwrap();
    let scrim = ui.rect("scrim").unwrap();
    assert_eq!((scrim.x, scrim.y, scrim.width, scrim.height), (0.0, 0.0, 320.0, 240.0));
    let dialog = ui.rect("dialog").unwrap();
    assert_eq!((dialog.x, dialog.y), (110.0, 90.0), "centred in the window");
    ui.resize(400, 300);
    let dialog = ui.rect("dialog").unwrap();
    assert_eq!((dialog.x, dialog.y), (150.0, 120.0), "and again when it resizes");
    ui.send(false);
    ui.rect("scrim").unwrap_err();
    ui.send(true);
    assert_eq!(ui.rect("scrim").unwrap().width, 400.0);
    ui.assert_clean();
}
