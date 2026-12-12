//! A clipping node with round corners (a menu, a dialog) cuts what lies inside it along those corners.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Overflow, Position, Size, Style};
use zelazo_test::Harness;

struct Menu {
    clips: bool,
}

impl App for Menu {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let overflow = if self.clips { Overflow::Clip } else { Overflow::Visible };
        let row = Element::container("row")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("#ff0000".into()),
                ..Style::default()
            });
        Element::container("root").child(
            Element::container("menu")
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: zelazo_ir::Edges {
                        top: Some(20.0),
                        left: Some(20.0),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(100.0),
                        height: Dimension::Px(60.0),
                    },
                    overflow_x: overflow,
                    overflow_y: overflow,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    radius: Some("radius.lg".into()),
                    ..Style::default()
                })
                .child(row),
        )
    }
}

fn red(pixel: Option<[u8; 4]>) -> bool {
    pixel.is_some_and(|[r, g, b, _]| r > 200 && g < 60 && b < 60)
}

#[test]
fn what_lies_in_a_round_clipping_box_is_cut_along_its_corners() {
    let mut h = Harness::new(Menu { clips: true }).size(200, 120);
    let frame = h.frame().unwrap();
    assert!(!red(frame.pixel(20, 20)), "the corner is cut off");
    assert!(!red(frame.pixel(21, 21)));
    assert!(red(frame.pixel(30, 21)), "the top edge past the corner is not");
    assert!(red(frame.pixel(70, 35)), "nor the middle");
    assert!(red(frame.pixel(20, 45)), "nor a row below the corner's reach");
    h.assert_clean();

    let mut h = Harness::new(Menu { clips: false }).size(200, 120);
    let frame = h.frame().unwrap();
    assert!(red(frame.pixel(20, 20)), "a box that does not clip cuts nothing");
}
