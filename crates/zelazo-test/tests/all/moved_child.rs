//! A child that moves from one node to another in one frame (a table's sort mark going to another column) leaves
//! nothing of itself behind in the kept scene, also when its new place is clipped away.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Overflow, Size};
use zelazo_test::Harness;

struct Header {
    mark_on_first: bool,
    first_width: f32,
}

impl App for Header {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.mark_on_first = !self.mark_on_first;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let cell = |key: &str, mark: bool, width: f32| {
            let cell = Element::container(key.to_owned())
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(width),
                        height: Dimension::Px(30.0),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .child(Element::text(format!("{key}-title"), "Title"));
            if mark {
                cell.child(Element::text(format!("{key}-mark"), "^"))
            } else {
                cell
            }
        };
        Element::container("strip")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(30.0),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .with_children([
                cell("a", self.mark_on_first, self.first_width),
                cell("b", !self.mark_on_first, 100.0),
            ])
    }
}

#[test]
fn a_mark_moved_to_a_clipped_node_is_gone_from_where_it_was() {
    for first_width in [120.0, 210.0] {
        let mut h = Harness::new(Header {
            mark_on_first: true,
            first_width,
        })
        .size(400, 100);
        h.frame().unwrap();
        h.send(());
        h.assert_clean();
        h.send(());
        h.assert_clean();
    }
}
